//! Installed recomps and emulators: listing and removing them. Each lives in the player's
//! emulators or recomps folder with a `romora.json` record: emulators in `<emulators>/<id>/`,
//! ports in `<recomps>/<console>/<id>/` (RomM platform slug, like the catalog). Older flat
//! `<recomps>/<id>/` installs are still found and updated in place.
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

/// Every Romora install under `dirs`, as `(folder, record)`: direct children and one console
/// folder deep. Never follows links, hidden folders or the inside of an install.
pub fn installed_in(dirs: &[PathBuf]) -> Vec<(PathBuf, Installed)> {
    fn visit(root: &Path, depth: usize, found: &mut Vec<(PathBuf, Installed)>) {
        let Ok(entries) = std::fs::read_dir(root) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for entry in entries {
            // `file_type` does not follow symlinks, so a link to elsewhere is skipped.
            if !entry.file_type().is_ok_and(|t| t.is_dir()) || entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let dir = entry.path();
            if let Some(info) = read_installed(&dir) {
                found.push((dir, info));
            } else if depth > 0 && !dir.join(INSTALLED_FILE).exists() {
                visit(&dir, depth - 1, found);
            }
        }
    }
    let mut found = Vec::new();
    for dir in dirs {
        visit(dir, 1, &mut found);
    }
    found
}

pub async fn write_installed(dir: &Path, info: &Installed) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(info).map_err(std::io::Error::other)?;
    tokio::fs::write(dir.join(INSTALLED_FILE), json).await
}

#[tauri::command]
pub fn installed_apps(app: AppHandle) -> Result<Vec<Installed>, String> {
    Ok(installed_in(&app_dirs(&app.state::<Library>()))
        .into_iter()
        .map(|(_, info)| info)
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
    for (dir, info) in installed_in(&app_dirs(&app.state::<Library>())) {
        if info.id == id {
            tokio::fs::remove_dir_all(&dir).await.map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(dir: &Path, id: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let info = Installed { id: id.into(), version: "1".into(), file: "a.zip".into(), path: dir.to_string_lossy().into() };
        std::fs::write(dir.join(INSTALLED_FILE), serde_json::to_string(&info).unwrap()).unwrap();
    }

    #[test]
    fn finds_flat_and_console_installs_but_not_inside_them() {
        let root = std::env::temp_dir().join(format!("romora-installed-in-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let recomps = root.join("recomps");
        record(&recomps.join("old"), "old");
        record(&recomps.join("n64").join("zelda64recomp"), "zelda64recomp");
        // An install's own subfolders are never searched, even if one holds a record.
        record(&recomps.join("old").join("nested"), "nested");
        // Hidden folders (download staging) are skipped.
        record(&recomps.join("n64").join(".banjo.download"), "banjo");
        let mut ids: Vec<_> = installed_in(&[recomps]).into_iter().map(|(_, i)| i.id).collect();
        ids.sort();
        assert_eq!(ids, ["old", "zelda64recomp"]);
        std::fs::remove_dir_all(root).ok();
    }
}
