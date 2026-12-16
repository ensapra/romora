//! A port that keeps a tree of save files (folders inside folders) in a shared folder, as
//! some Android ports do, or an emulator that keeps one folder per game (PSP `SAVEDATA`, 3DS
//! and Wii title folders). Save sync moves single files, so the tree (or the game's folders)
//! travels as one archive in the game's save folder: packed after the game, unpacked before
//! the next one.
//!
//! The archive holds the files under their path in the folder plus `.romora-times.json`
//! (each file's modified time), so a file is only put back when the archive's copy is newer.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TIMES: &str = ".romora-times.json";
const MAX_FILES: usize = 4_000;
const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_TOTAL: u64 = 512 * 1024 * 1024;
const MAX_DEPTH: usize = 12;

fn seconds(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}

/// Names never packed: hidden files, Romora's own temporary files, archives.
fn skipped(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with('.') || n.ends_with(".romora-tmp") || n.ends_with(".tmp") || n.ends_with(".romora-saves.zip")
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut BTreeMap<String, PathBuf>) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(()) };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_symlink() || skipped(&name) {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            walk(root, &path, depth + 1, out)?;
        } else if kind.is_file() {
            if out.len() >= MAX_FILES {
                return Err("The port's save folder holds too many files to sync".into());
            }
            let rel = path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
            out.insert(rel, path);
        }
    }
    Ok(())
}

/// After the game: packs `dir` into `archive` when anything in it changed. Returns whether it
/// wrote the archive. An empty folder never replaces an archive (a fresh device).
pub fn pack(dir: &Path, archive: &Path) -> Result<bool, String> {
    let mut files = BTreeMap::new();
    walk(dir, dir, 0, &mut files)?;
    write_archive(&files, archive)
}

/// The top folders the archive already holds (a game's save folders from before).
fn archived_folders(archive: &Path) -> BTreeSet<String> {
    let Ok(file) = std::fs::File::open(archive) else { return BTreeSet::new() };
    let Ok(mut zip) = zip::ZipArchive::new(file) else { return BTreeSet::new() };
    (0..zip.len())
        .filter_map(|i| {
            let entry = zip.by_index_raw(i).ok()?;
            let name = entry.name().ok()?.into_owned();
            name.split_once('/').map(|(top, _)| top.to_string())
        })
        .collect()
}

/// After the game, for folders that hold one sub-folder per game: packs this game's
/// sub-folders of `dir` into `archive`. They are the ones already in its archive plus every
/// one with a file written since `since` (the game ran then, nothing else did). Returns
/// whether it wrote the archive.
pub fn pack_game_folders(dir: &Path, archive: &Path, since: SystemTime) -> Result<bool, String> {
    let before = archived_folders(archive);
    let mut files = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(false) };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.file_type().is_ok_and(|t| t.is_dir()) || skipped(&name) {
            continue;
        }
        let mut sub = BTreeMap::new();
        walk(dir, &entry.path(), 1, &mut sub)?;
        let written = sub.values().any(|p| modified(p).is_some_and(|t| t >= since));
        if before.contains(&name) || written {
            if files.len() + sub.len() > MAX_FILES {
                return Err("The game's save folders hold too many files to sync".into());
            }
            files.append(&mut sub);
        }
    }
    write_archive(&files, archive)
}

/// Writes `files` (archive name -> file) to `archive` unless it already holds exactly them.
/// An empty set never replaces an archive (a fresh device).
fn write_archive(files: &BTreeMap<String, PathBuf>, archive: &Path) -> Result<bool, String> {
    if files.is_empty() {
        return Ok(false);
    }
    let mut times = BTreeMap::new();
    let mut newest = UNIX_EPOCH;
    let mut total = 0u64;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    for (name, path) in files {
        let time = modified(path).unwrap_or(UNIX_EPOCH);
        newest = newest.max(time);
        times.insert(name.clone(), seconds(time));
        zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
        let file = std::fs::File::open(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        let copied = std::io::copy(&mut file.take(MAX_FILE + 1), &mut zip).map_err(|e| e.to_string())?;
        if copied > MAX_FILE {
            return Err(format!("{name} is too large to sync"));
        }
        total += copied;
        if total > MAX_TOTAL {
            return Err("The port's saves are too large to sync".into());
        }
    }
    zip.start_file(TIMES, options).map_err(|e| e.to_string())?;
    zip.write_all(&serde_json::to_vec(&times).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
    if std::fs::read(archive).ok().as_deref() == Some(bytes.as_slice()) {
        return Ok(false);
    }
    if let Some(parent) = archive.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
    }
    let tmp = archive.with_extension("romora-tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    // "Keep newest" sync compares modified times: the archive is as new as its newest save.
    let _ = std::fs::File::options().write(true).open(&tmp).and_then(|f| f.set_modified(newest));
    std::fs::rename(&tmp, archive).map_err(|e| format!("Could not replace {}: {e}", archive.display()))?;
    Ok(true)
}

/// A safe path inside the folder for an archive entry, or None.
fn inside(dir: &Path, name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    if name.is_empty() || name.contains('\\') || name.contains(':') || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(dir.join(p))
}

/// What an unpack did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Unpacked {
    /// Files written from the archive.
    pub written: usize,
    /// Files left alone because the copy already there is newer than the archive's.
    pub newer_here: usize,
}

/// Before the game: puts the archive's files in `dir` where they are newer than the copy
/// there (or missing). Every entry is checked before any file is written.
pub fn unpack(archive: &Path, dir: &Path) -> Result<Unpacked, String> {
    let Ok(file) = std::fs::File::open(archive) else { return Ok(Unpacked::default()) };
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("Invalid save archive {}: {e}", archive.display()))?;
    if zip.len() > MAX_FILES + 1 {
        return Err("The save archive holds too many files".into());
    }
    let times: BTreeMap<String, u64> = {
        let entry = zip.by_name(TIMES).map_err(|_| "The save archive has no file times".to_string())?;
        let mut bytes = Vec::new();
        entry.take(4 * 1024 * 1024).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?
    };
    let mut plan = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if name == TIMES {
            continue;
        }
        if !entry.is_file() || entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err("The save archive holds a link or folder entry".into());
        }
        if entry.size() > MAX_FILE {
            return Err(format!("{name} in the save archive is too large"));
        }
        total += entry.size();
        if total > MAX_TOTAL {
            return Err("The save archive is too large".into());
        }
        let target = inside(dir, &name).ok_or_else(|| format!("Unsafe path in the save archive: {name}"))?;
        let time = *times.get(&name).ok_or("The save archive is missing a file time")?;
        plan.push((i, target, time));
    }
    let mut done = Unpacked::default();
    for (i, target, time) in plan {
        if let Some(here) = modified(&target).map(seconds).filter(|&t| t >= time) {
            done.newer_here += usize::from(here > time);
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
        }
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let tmp = target.with_extension("romora-tmp");
        let mut out = std::fs::File::create(&tmp).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
        std::io::copy(&mut (&mut entry).take(MAX_FILE), &mut out).map_err(|e| e.to_string())?;
        let _ = out.set_modified(UNIX_EPOCH + Duration::from_secs(time));
        drop(out);
        std::fs::rename(&tmp, &target).map_err(|e| format!("Could not replace {}: {e}", target.display()))?;
        done.written += 1;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-tree-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_save_tree_round_trips_through_one_archive() {
        let port = tmp("port");
        std::fs::create_dir_all(port.join("slot1/sub")).unwrap();
        std::fs::write(port.join("slot1/sub/game.dat"), b"progress").unwrap();
        std::fs::write(port.join("options.ini"), b"x").unwrap();
        std::fs::write(port.join(".hidden"), b"skip").unwrap();
        let saves = tmp("saves");
        let archive = saves.join("port-1.romora-saves.zip");
        assert!(pack(&port, &archive).unwrap());
        assert!(!pack(&port, &archive).unwrap(), "unchanged saves leave the archive alone");

        let other = tmp("other-device");
        assert_eq!(unpack(&archive, &other).unwrap().written, 2);
        assert_eq!(std::fs::read(other.join("slot1/sub/game.dat")).unwrap(), b"progress");
        assert!(!other.join(".hidden").exists());
        assert_eq!(unpack(&archive, &other).unwrap().written, 0, "files as new as the archive's stay");
    }

    #[test]
    fn an_empty_folder_never_replaces_the_archive() {
        let port = tmp("empty");
        let archive = tmp("empty-saves").join("a.romora-saves.zip");
        assert!(!pack(&port, &archive).unwrap());
        assert!(!archive.exists());
    }

    #[test]
    fn unsafe_entry_paths_are_refused() {
        let d = tmp("unsafe");
        assert!(inside(&d, "../x").is_none());
        assert!(inside(&d, "/etc/x").is_none());
        assert!(inside(&d, "a\\b").is_none());
        assert!(inside(&d, "ok/file.sav").is_some());
    }

    #[test]
    fn game_folders_keep_only_this_games_folders() {
        let emu = tmp("savedata");
        let old = SystemTime::now() - Duration::from_secs(3600);
        let set_time = |p: &Path, t: SystemTime| std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
        for (folder, file) in [("ULUS10041", "DATA.BIN"), ("ULUS10041DATA", "SYS.BIN"), ("NPJH50017", "DATA.BIN")] {
            std::fs::create_dir_all(emu.join(folder)).unwrap();
            std::fs::write(emu.join(folder).join(file), folder).unwrap();
            set_time(&emu.join(folder).join(file), old);
        }
        let saves = tmp("savedata-game");
        let archive = saves.join("psp.romora-saves.zip");
        let started = SystemTime::now() - Duration::from_secs(5);
        // Nothing written while the game ran, nothing archived before: no archive.
        assert!(!pack_game_folders(&emu, &archive, started).unwrap());
        // The game writes its folder: only that one is packed.
        std::fs::write(emu.join("ULUS10041/DATA.BIN"), b"progress").unwrap();
        assert!(pack_game_folders(&emu, &archive, started).unwrap());
        assert_eq!(archived_folders(&archive), BTreeSet::from(["ULUS10041".to_string()]));
        // Next session it writes a second folder; the first stays in its archive.
        let later = SystemTime::now() + Duration::from_secs(1);
        std::fs::write(emu.join("ULUS10041DATA/SYS.BIN"), b"new").unwrap();
        set_time(&emu.join("ULUS10041DATA/SYS.BIN"), later + Duration::from_secs(5));
        assert!(pack_game_folders(&emu, &archive, later).unwrap());
        assert_eq!(archived_folders(&archive), BTreeSet::from(["ULUS10041".to_string(), "ULUS10041DATA".to_string()]));
        // Another device gets this game's folders and nothing else.
        let other = tmp("savedata-other");
        assert_eq!(unpack(&archive, &other).unwrap().written, 2);
        assert!(other.join("ULUS10041/DATA.BIN").is_file() && !other.join("NPJH50017").exists());
    }
}
