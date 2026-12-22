//! Where Romora keeps things on disk (games, saves, emulators, recomps), and moving a
//! location without losing anything: files are copied and checked before the old copy goes.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::library::{dir_size, Library};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Roms,
    Saves,
    Emulators,
    Recomps,
    /// BIOS, firmware and key files, one folder per console.
    Bios,
    /// Game shortcuts for other front ends, one folder per console (see shortcuts.rs).
    Shortcuts,
}

impl Place {
    /// Locations that can be listed in the UI. This is intentionally separate from whether the
    /// platform permits relocating them: Android still has useful default games and saves paths.
    pub fn listable() -> &'static [Place] {
        let platform = crate::platform::current();
        match platform.os {
            crate::platform::HostOs::Windows | crate::platform::HostOs::Linux => {
                &[Place::Roms, Place::Saves, Place::Emulators, Place::Recomps, Place::Bios, Place::Shortcuts]
            }
            // No shortcuts on macOS yet (shortcuts.rs).
            crate::platform::HostOs::Macos => &[Place::Roms, Place::Saves, Place::Emulators, Place::Recomps, Place::Bios],
            crate::platform::HostOs::Android | crate::platform::HostOs::Ios => &[Place::Roms, Place::Saves, Place::Shortcuts],
            crate::platform::HostOs::Unknown => &[],
        }
    }

    /// Locations the player may move on this platform.
    pub fn available() -> &'static [Place] {
        if !crate::platform::current().capabilities.storage_folder_selection { return &[]; }
        Self::listable()
    }

    pub fn default_name(self) -> &'static str {
        match self {
            Place::Roms => "roms",
            Place::Saves => "saves",
            Place::Emulators => "emulators",
            Place::Recomps => "recomps",
            Place::Bios => "bios",
            Place::Shortcuts => "shortcuts",
        }
    }
}

/// Refuses moves that would nest one location inside the other.
pub fn check_move(from: &Path, to: &Path) -> Result<(), String> {
    if to.as_os_str().is_empty() || !to.is_absolute() {
        return Err("Choose a full folder path.".into());
    }
    if to.starts_with(from) || from.starts_with(to) {
        return Err("The new folder can't be inside the current one, or the other way round.".into());
    }
    Ok(())
}

/// What a move left behind.
#[derive(Debug, Default, Serialize)]
pub struct MoveReport {
    /// Files now in the new folder.
    pub moved: u64,
    /// Files left in the old folder because the new one already had a file at that path.
    pub kept: Vec<String>,
}

/// Moves everything inside `from` into `to`, merging into whatever `to` already holds.
///
/// Nothing that is already in `to` is ever deleted or replaced: a clash leaves the old file
/// where it was and lists it in `kept`. On one drive files are renamed (instant); across drives
/// each file is copied, checked for size, and only then removed from `from`.
pub fn merge_into(from: &Path, to: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<MoveReport, String> {
    check_move(from, to)?;
    std::fs::create_dir_all(to).map_err(|e| format!("Could not create {}: {e}", to.display()))?;
    let mut report = MoveReport::default();
    if from.is_dir() {
        let total = dir_size(from);
        let mut done = 0;
        merge_dir(from, to, Path::new(""), false, &mut report, &mut done, total, progress)?;
        let _ = std::fs::remove_dir(from); // only succeeds when nothing was kept
    }
    Ok(report)
}

/// Lays `from` over `to`, replacing files with the same path. For installing a newer release over
/// an older one: whatever the program saved in its own folder stays.
pub fn overlay(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut report = MoveReport::default();
    merge_dir(from, to, Path::new(""), true, &mut report, &mut 0, 0, &mut |_, _| {})
}

#[allow(clippy::too_many_arguments)]
fn merge_dir(
    src: &Path,
    dst: &Path,
    rel: &Path,
    replace: bool,
    report: &mut MoveReport,
    done: &mut u64,
    total: u64,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let here = rel.join(entry.file_name());
        let meta = std::fs::symlink_metadata(&from).map_err(|e| e.to_string())?;
        // A newer macOS app replaces the old one whole: leftovers inside a bundle would
        // break its signature. Bundles hold the program only, never the player's data.
        if replace && meta.is_dir() && is_app_bundle(&from) && to.is_dir() {
            std::fs::remove_dir_all(&to).map_err(|e| format!("Could not replace {}: {e}", to.display()))?;
        }
        if meta.is_symlink() {
            // Links inside programs (macOS frameworks) are moved as they are.
            if std::fs::symlink_metadata(&to).is_ok() {
                if !replace || (to.is_dir() && !to.is_symlink()) {
                    report.kept.push(here.to_string_lossy().into_owned());
                    continue;
                }
                std::fs::remove_file(&to).map_err(|e| format!("Could not replace {}: {e}", to.display()))?;
            }
            if std::fs::rename(&from, &to).is_err() {
                // Another drive: make the same link there.
                copy_link(&from, &to)?;
                std::fs::remove_file(&from).map_err(|e| e.to_string())?;
            }
            report.moved += 1;
        } else if meta.is_dir() {
            if to.is_dir() {
                merge_dir(&from, &to, &here, replace, report, done, total, progress)?;
                let _ = std::fs::remove_dir(&from);
            } else if to.exists() {
                report.kept.push(here.to_string_lossy().into_owned());
            } else {
                let size = dir_size(&from);
                if std::fs::rename(&from, &to).is_ok() {
                    *done += size;
                    report.moved += count_files(&to);
                    progress(*done, total);
                } else {
                    merge_dir(&from, &to, &here, replace, report, done, total, progress)?;
                    let _ = std::fs::remove_dir(&from);
                }
            }
        } else if meta.is_file() {
            if to.exists() {
                if !replace || to.is_dir() {
                    report.kept.push(here.to_string_lossy().into_owned());
                    continue;
                }
                std::fs::remove_file(&to).map_err(|e| format!("Could not replace {}: {e}", to.display()))?;
            }
            if std::fs::rename(&from, &to).is_err() {
                copy_checked(&from, &to, meta.len())?;
                std::fs::remove_file(&from).map_err(|e| e.to_string())?;
            }
            *done += meta.len();
            report.moved += 1;
            progress(*done, total);
        }
    }
    Ok(())
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> Result<(), String> {
    let target = std::fs::read_link(from).map_err(|e| format!("Could not read {}: {e}", from.display()))?;
    std::os::unix::fs::symlink(target, to).map_err(|e| format!("Could not link {}: {e}", to.display()))
}

#[cfg(not(unix))]
fn copy_link(from: &Path, _to: &Path) -> Result<(), String> {
    Err(format!("Could not move the link {}", from.display()))
}

fn is_app_bundle(dir: &Path) -> bool {
    dir.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) && dir.join("Contents").is_dir()
}

fn copy_checked(from: &Path, to: &Path, len: u64) -> Result<(), String> {
    let copied = std::fs::copy(from, to).map_err(|e| format!("Could not copy {}: {e}", from.display()))?;
    let landed = std::fs::metadata(to).map(|m| m.len()).unwrap_or(0);
    if copied != len || landed != len {
        let _ = std::fs::remove_file(to);
        return Err(format!("{} did not copy completely; the original is untouched", from.display()));
    }
    Ok(())
}

fn count_files(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 1 };
    entries
        .flatten()
        .map(|e| if e.path().is_dir() { count_files(&e.path()) } else { 1 })
        .sum()
}

// ---------- Commands ----------

#[derive(Serialize)]
pub struct Folder {
    place: Place,
    path: String,
    default_path: String,
    is_default: bool,
    /// Bytes currently stored there.
    size: u64,
}

fn folders(lib: &Library) -> Vec<(Place, PathBuf, PathBuf)> {
    Place::listable().iter().map(|&p| (p, lib.folder(p), lib.default_folder(p))).collect()
}

async fn describe(list: Vec<(Place, PathBuf, PathBuf)>) -> Result<Vec<Folder>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        list.into_iter()
            .map(|(place, path, default)| Folder {
                place,
                // Shortcuts weigh nothing worth counting (and may be the whole Desktop).
                size: if place == Place::Shortcuts { 0 } else { dir_size(&path) },
                is_default: path == default,
                path: path.to_string_lossy().into_owned(),
                default_path: default.to_string_lossy().into_owned(),
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn storage_folders(lib: State<'_, Library>) -> Result<Vec<Folder>, String> {
    describe(folders(&lib)).await
}

#[derive(Clone, Serialize)]
struct MoveProgress {
    place: Place,
    done: u64,
    total: u64,
}

/// Points a location somewhere else (or back to its default when `path` is null) and moves
/// what is already there. Progress arrives as `move-progress` events.
#[derive(Serialize)]
pub struct FolderChange {
    folders: Vec<Folder>,
    /// Files left in the old folder because the new one already had them.
    kept: Vec<String>,
}

/// With `move_files` off, the new folder is simply used as it is and the old one is left alone.
#[tauri::command]
pub async fn set_storage_folder(
    app: AppHandle,
    lib: State<'_, Library>,
    place: Place,
    path: Option<String>,
    move_files: bool,
) -> Result<FolderChange, String> {
    if !Place::available().contains(&place) {
        return Err("That location can't be changed on this device.".into());
    }
    if lib.moving.swap(true, Ordering::SeqCst) {
        return Err("Another folder is still moving.".into());
    }
    // Checked after claiming `moving`, which stops new downloads from starting. Paused ones
    // are fine: their partial files move with the folder.
    let handle = app.clone();
    let downloads = handle.state::<crate::downloads::Downloads>();
    if place != Place::Saves && downloads.any_running() {
        lib.moving.store(false, Ordering::SeqCst);
        return Err("Pause or finish downloads first.".into());
    }
    // Checked after claiming `moving`: a sync checks `moving` after taking its lock, so one of
    // the two always sees the other.
    if place == Place::Saves && crate::saves::syncing() {
        lib.moving.store(false, Ordering::SeqCst);
        return Err("Wait for save sync to finish first.".into());
    }
    let result = async {
        let from = lib.folder(place);
        let to = path.map(PathBuf::from).unwrap_or_else(|| lib.default_folder(place));
        let mut kept = Vec::new();
        // Shortcuts are never moved (the folder may be the Desktop): new ones go to the new folder.
        let shortcuts = place == Place::Shortcuts;
        if to != from {
            if !shortcuts {
                check_move(&from, &to)?;
            }
            if move_files && !shortcuts {
                let (f, t) = (from.clone(), to.clone());
                let progress = app.clone();
                let report = tauri::async_runtime::spawn_blocking(move || {
                    merge_into(&f, &t, &mut |done, total| {
                        let _ = progress.emit("move-progress", MoveProgress { place, done, total });
                    })
                })
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| format!("{e}. Nothing was deleted; files already moved are in {}.", to.display()))?;
                kept = report.kept;
            } else {
                std::fs::create_dir_all(&to).map_err(|e| format!("Could not create {}: {e}", to.display()))?;
            }
            let is_default = to == lib.default_folder(place);
            lib.set_folder(place, if is_default { None } else { Some(to) })?;
            if place == Place::Roms {
                let _ = app.emit("games-changed", ());
            }
        }
        Ok::<FolderChange, String>(FolderChange { folders: describe(folders(&lib)).await?, kept })
    }
    .await;
    lib.moving.store(false, Ordering::SeqCst);
    downloads.pump();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-storage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn moves_everything() {
        let root = tmp("moves");
        let from = root.join("a");
        let to = root.join("b");
        std::fs::create_dir_all(from.join("snes")).unwrap();
        std::fs::write(from.join("snes/game.sfc"), b"rom").unwrap();
        std::fs::write(from.join("top.txt"), b"x").unwrap();
        let r = merge_into(&from, &to, &mut |_, _| {}).unwrap();
        assert_eq!(r.moved, 2);
        assert!(r.kept.is_empty());
        assert_eq!(std::fs::read(to.join("snes/game.sfc")).unwrap(), b"rom");
        assert!(!from.exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn never_replaces_what_is_there() {
        let root = tmp("merge");
        let from = root.join("a");
        let to = root.join("b");
        std::fs::create_dir_all(from.join("snes")).unwrap();
        std::fs::create_dir_all(to.join("snes")).unwrap();
        std::fs::write(from.join("snes/same.sfc"), b"old-device").unwrap();
        std::fs::write(from.join("snes/new.sfc"), b"n").unwrap();
        std::fs::write(to.join("snes/same.sfc"), b"already-there").unwrap();
        std::fs::write(to.join("theirs.txt"), b"t").unwrap();
        let r = merge_into(&from, &to, &mut |_, _| {}).unwrap();
        assert_eq!(std::fs::read(to.join("snes/same.sfc")).unwrap(), b"already-there");
        assert_eq!(std::fs::read(from.join("snes/same.sfc")).unwrap(), b"old-device");
        assert_eq!(std::fs::read(to.join("snes/new.sfc")).unwrap(), b"n");
        assert!(to.join("theirs.txt").exists());
        assert_eq!(r.kept.len(), 1);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn copy_is_checked() {
        let root = tmp("copy");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("f"), vec![7u8; 4096]).unwrap();
        copy_checked(&root.join("f"), &root.join("g"), 4096).unwrap();
        assert_eq!(std::fs::read(root.join("g")).unwrap().len(), 4096);
        assert!(copy_checked(&root.join("f"), &root.join("h"), 5000).is_err());
        assert!(!root.join("h").exists());
        assert!(root.join("f").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn overlay_updates_and_keeps_the_rest() {
        let root = tmp("overlay");
        let rel = root.join("release");
        let app = root.join("app");
        std::fs::create_dir_all(&rel).unwrap();
        std::fs::create_dir_all(app.join("saves")).unwrap();
        std::fs::write(rel.join("game.exe"), b"v2").unwrap();
        std::fs::write(app.join("game.exe"), b"v1").unwrap();
        std::fs::write(app.join("saves/slot1"), b"progress").unwrap();
        overlay(&rel, &app).unwrap();
        assert_eq!(std::fs::read(app.join("game.exe")).unwrap(), b"v2");
        assert_eq!(std::fs::read(app.join("saves/slot1")).unwrap(), b"progress");
        std::fs::remove_dir_all(root).ok();
    }

    #[cfg(unix)]
    #[test]
    fn overlay_replaces_mac_apps_whole_and_keeps_links() {
        let root = tmp("overlay-app");
        let (rel, app) = (root.join("release"), root.join("app"));
        let new = rel.join("Emu.app/Contents/Frameworks/Qt.framework/Versions/B");
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("Qt"), b"v2").unwrap();
        std::os::unix::fs::symlink("B", new.parent().unwrap().join("Current")).unwrap();
        let old = app.join("Emu.app/Contents/Frameworks/Qt.framework/Versions/A");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("Qt"), b"v1").unwrap();
        std::fs::write(app.join("settings.ini"), b"mine").unwrap();
        overlay(&rel, &app).unwrap();
        let versions = app.join("Emu.app/Contents/Frameworks/Qt.framework/Versions");
        assert!(!versions.join("A").exists(), "the old bundle's files are gone");
        assert_eq!(std::fs::read(versions.join("Current/Qt")).unwrap(), b"v2");
        assert!(std::fs::symlink_metadata(versions.join("Current")).unwrap().is_symlink());
        assert_eq!(std::fs::read(app.join("settings.ini")).unwrap(), b"mine");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn refuses_nesting() {
        let root = tmp("nest");
        assert!(check_move(&root, &root.join("inner")).is_err());
        assert!(check_move(&root.join("inner"), &root).is_err());
    }

    #[test]
    fn missing_source_is_fine() {
        let root = tmp("missing");
        let r = merge_into(&root.join("nope"), &root.join("new"), &mut |_, _| {}).unwrap();
        assert_eq!(r.moved, 0);
        assert!(root.join("new").is_dir());
        std::fs::remove_dir_all(root).ok();
    }
}
