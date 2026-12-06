//! Installed recomps and emulators: listing and removing them. Each lives in the player's
//! emulators or recomps folder with a `romora.json` record: emulators in `<emulators>/<id>/`,
//! ports in `<recomps>/<console>/<id>/` (RomM platform slug, like the catalog). Older flat
//! `<recomps>/<id>/` installs are still found and updated in place.
//! Installing goes through the download queue (`downloads::install_app`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::library::Library;
use crate::platform::applications::{self, AndroidApp};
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

/// Runs off the main thread: on Android it asks the system which apps are installed.
#[tauri::command(async)]
pub fn installed_apps(app: AppHandle) -> Result<Vec<Installed>, String> {
    let recorded = installed_in(&app_dirs(&app.state::<Library>()))
        .into_iter()
        .map(|(_, info)| info)
        .fold(Vec::<Installed>::new(), |mut all, i| {
            if !all.iter().any(|a| a.id == i.id) {
                all.push(i);
            }
            all
        });
    if !cfg!(target_os = "android") {
        return Ok(recorded);
    }
    let catalog = android_packages();
    let packages: Vec<String> = catalog.iter().map(|(_, p)| p.clone()).collect();
    Ok(on_android(recorded, &catalog, &applications::installed_packages(&app, &packages)))
}

/// Each catalog entry with an Android app, as `(catalog id, package)`.
fn android_packages() -> Vec<(String, String)> {
    crate::catalog::bundled()
        .into_iter()
        .filter_map(|m| {
            let package = m.build_for("android")?.android.as_ref()?.package.clone();
            Some((m.id, package))
        })
        .collect()
}

/// On Android an emulator counts as installed when Android has its app, however it got there
/// (Romora's download or a store). A downloaded APK the player has not installed does not count.
fn on_android(recorded: Vec<Installed>, catalog: &[(String, String)], installed: &[AndroidApp]) -> Vec<Installed> {
    catalog
        .iter()
        .filter_map(|(id, package)| {
            let app = installed.iter().find(|a| &a.package == package)?;
            Some(match recorded.iter().find(|r| &r.id == id) {
                Some(r) => Installed { version: if app.version.is_empty() { r.version.clone() } else { app.version.clone() }, ..r.clone() },
                None => Installed { id: id.clone(), version: app.version.clone(), file: String::new(), path: String::new() },
            })
        })
        .collect()
}

#[tauri::command]
pub async fn uninstall_app(app: AppHandle, id: String) -> Result<(), String> {
    if id.is_empty() || id.contains(['/', '\\', '.']) {
        return Err("invalid id".into());
    }
    if cfg!(target_os = "android") {
        // The player confirms on Android's own screen; the app list refreshes when they return.
        if let Some((_, package)) = android_packages().into_iter().find(|(catalog_id, _)| *catalog_id == id) {
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || applications::open_uninstaller(&handle, &package))
                .await
                .map_err(|e| e.to_string())??;
        }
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
    fn android_counts_apps_android_has_installed() {
        let catalog = [("melonds".to_string(), "me.magnum.melonds".to_string()), ("azahar".to_string(), "org.azahar_emu.azahar".to_string()), ("ppsspp".to_string(), "org.ppsspp.ppsspp".to_string())];
        let recorded = vec![
            Installed { id: "melonds".into(), version: "1.0".into(), file: "m.apk".into(), path: "/e/melonds/m.apk".into() },
            // Downloaded but never installed: not counted.
            Installed { id: "azahar".into(), version: "2".into(), file: "a.apk".into(), path: "/e/azahar/a.apk".into() },
        ];
        let installed = [
            AndroidApp { package: "me.magnum.melonds".into(), version: "1.1".into() },
            // Installed from a store, never through Romora.
            AndroidApp { package: "org.ppsspp.ppsspp".into(), version: "".into() },
        ];
        let apps = on_android(recorded, &catalog, &installed);
        assert_eq!(apps.iter().map(|a| (a.id.as_str(), a.version.as_str(), a.file.as_str())).collect::<Vec<_>>(), [("melonds", "1.1", "m.apk"), ("ppsspp", "", "")]);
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
