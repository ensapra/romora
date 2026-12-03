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
}

impl Place {
    /// The locations a player can choose on this platform. Phones get games and saves only.
    pub fn available() -> &'static [Place] {
        if cfg!(desktop) {
            &[Place::Roms, Place::Saves, Place::Emulators, Place::Recomps]
        } else {
            &[Place::Roms, Place::Saves]
        }
    }

    pub fn default_name(self) -> &'static str {
        match self {
            Place::Roms => "roms",
            Place::Saves => "saves",
            Place::Emulators => "emulators",
            Place::Recomps => "recomps",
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

/// Moves everything inside `from` into `to`.
///
/// On the same drive each entry is renamed, which is instant. Otherwise everything is copied
/// and size-checked first; the originals are returned so the caller can delete them only after
/// the new location is saved. If anything fails, what was already copied or renamed is undone.
pub fn move_contents(from: &Path, to: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<Vec<PathBuf>, String> {
    check_move(from, to)?;
    std::fs::create_dir_all(to).map_err(|e| format!("Could not create {}: {e}", to.display()))?;
    let Ok(read) = std::fs::read_dir(from) else { return Ok(Vec::new()) };
    let entries: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
    for src in &entries {
        let name = src.file_name().unwrap_or_default();
        if to.join(name).exists() {
            return Err(format!("{} already has {}. Choose an empty folder.", to.display(), name.to_string_lossy()));
        }
    }

    // Fast path: rename within the same drive.
    let mut renamed: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut all_renamed = true;
    for src in &entries {
        let dst = to.join(src.file_name().unwrap_or_default());
        if std::fs::rename(src, &dst).is_ok() {
            renamed.push((src.clone(), dst));
        } else {
            all_renamed = false;
            break;
        }
    }
    if all_renamed {
        let _ = std::fs::remove_dir(from);
        return Ok(Vec::new());
    }
    for (src, dst) in renamed.iter().rev() {
        std::fs::rename(dst, src).map_err(|e| format!("Could not put {} back: {e}", src.display()))?;
    }

    // Different drive: copy, then check every file arrived whole.
    let total = dir_size(from);
    let mut done = 0u64;
    let mut created: Vec<PathBuf> = Vec::new();
    for src in &entries {
        let dst = to.join(src.file_name().unwrap_or_default());
        created.push(dst.clone());
        if let Err(e) = copy_tree(src, &dst, &mut done, total, progress) {
            for c in &created {
                let _ = if c.is_dir() { std::fs::remove_dir_all(c) } else { std::fs::remove_file(c) };
            }
            return Err(e);
        }
    }
    Ok(entries)
}

fn copy_tree(src: &Path, dst: &Path, done: &mut u64, total: u64, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(src).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            copy_tree(&entry.path(), &dst.join(entry.file_name()), done, total, progress)?;
        }
    } else if meta.is_file() {
        let copied = std::fs::copy(src, dst).map_err(|e| format!("Could not copy {}: {e}", src.display()))?;
        let landed = std::fs::metadata(dst).map(|m| m.len()).unwrap_or(0);
        if copied != meta.len() || landed != meta.len() {
            return Err(format!("{} did not copy completely", src.display()));
        }
        *done += copied;
        progress(*done, total);
    }
    Ok(())
}

/// Deletes the originals once the new location is in use.
pub fn remove_originals(from: &Path, originals: &[PathBuf]) {
    for p in originals {
        let _ = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
    }
    let _ = std::fs::remove_dir(from);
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
    Place::available().iter().map(|&p| (p, lib.folder(p), lib.default_folder(p))).collect()
}

async fn describe(list: Vec<(Place, PathBuf, PathBuf)>) -> Result<Vec<Folder>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        list.into_iter()
            .map(|(place, path, default)| Folder {
                place,
                size: dir_size(&path),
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
#[tauri::command]
pub async fn set_storage_folder(
    app: AppHandle,
    lib: State<'_, Library>,
    place: Place,
    path: Option<String>,
) -> Result<Vec<Folder>, String> {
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
        if to != from {
            let (f, t) = (from.clone(), to.clone());
            let originals = tauri::async_runtime::spawn_blocking(move || {
                move_contents(&f, &t, &mut |done, total| {
                    let _ = app.emit("move-progress", MoveProgress { place, done, total });
                })
            })
            .await
            .map_err(|e| e.to_string())??;
            let is_default = to == lib.default_folder(place);
            lib.set_folder(place, if is_default { None } else { Some(to) })?;
            tauri::async_runtime::spawn_blocking(move || remove_originals(&from, &originals))
                .await
                .map_err(|e| e.to_string())?;
        }
        describe(folders(&lib)).await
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
        let leftovers = move_contents(&from, &to, &mut |_, _| {}).unwrap();
        remove_originals(&from, &leftovers);
        assert_eq!(std::fs::read(to.join("snes/game.sfc")).unwrap(), b"rom");
        assert!(to.join("top.txt").exists());
        assert!(!from.exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn copy_keeps_originals_until_told() {
        let root = tmp("copy");
        let from = root.join("a");
        let to = root.join("b");
        std::fs::create_dir_all(from.join("d")).unwrap();
        std::fs::write(from.join("d/f"), vec![7u8; 4096]).unwrap();
        let mut done = 0;
        copy_tree(&from.join("d"), &to.join("d"), &mut done, 4096, &mut |_, _| {}).unwrap();
        assert_eq!(done, 4096);
        assert!(from.join("d/f").exists());
        assert_eq!(std::fs::read(to.join("d/f")).unwrap().len(), 4096);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn refuses_clashes_and_nesting() {
        let root = tmp("clash");
        let from = root.join("a");
        let to = root.join("b");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("same"), b"1").unwrap();
        std::fs::write(to.join("same"), b"2").unwrap();
        assert!(move_contents(&from, &to, &mut |_, _| {}).is_err());
        assert_eq!(std::fs::read(from.join("same")).unwrap(), b"1");
        assert!(check_move(&from, &from.join("inner")).is_err());
        assert!(check_move(&from.join("inner"), &from).is_err());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn missing_source_is_fine() {
        let root = tmp("missing");
        assert!(move_contents(&root.join("nope"), &root.join("new"), &mut |_, _| {}).unwrap().is_empty());
        assert!(root.join("new").is_dir());
        std::fs::remove_dir_all(root).ok();
    }
}
