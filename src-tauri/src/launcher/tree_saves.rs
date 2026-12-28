//! A port that keeps a tree of save files (folders inside folders) in a shared folder, as
//! some Android ports do, or an emulator that keeps one folder per game (PSP `SAVEDATA`, 3DS
//! and Wii title folders). Save sync moves single files, so the tree (or the game's folders)
//! travels as one ZIP in the game's save folder: packed after the game, unpacked before the
//! next one (`save_files`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::save_files;

const MAX_FILES: usize = 4_000;
const MAX_DEPTH: usize = 12;

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}

/// Names never packed: hidden files, Romora's own temporary files, archives.
fn skipped(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with('.') || n.ends_with(".romora-tmp") || n.ends_with(".tmp") || n.ends_with(save_files::ARCHIVE)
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

/// Every save file in `dir`, by its path there.
pub fn files(dir: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut files = BTreeMap::new();
    walk(dir, dir, 0, &mut files)?;
    Ok(files)
}

/// Every save file in the sub-folders of `dir` that are `mine`.
pub fn files_in(dir: &Path, mine: impl Fn(&str) -> bool) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|t| t.is_dir()) && !skipped(&name) && mine(&name) {
            walk(dir, &entry.path(), 1, &mut files)?;
        }
    }
    Ok(files)
}

/// After the game: packs `dir` into `archive` when anything in it changed. Returns whether it
/// wrote the archive. An empty folder never replaces an archive (a fresh device).
pub fn pack(dir: &Path, archive: &Path) -> Result<bool, String> {
    save_files::pack(&files(dir)?, archive)
}

/// For folders that hold one sub-folder per game: packs this game's sub-folders of `dir` (see
/// [`game_folders`]) into `archive`. Returns whether it wrote the archive.
pub fn pack_game_folders(dir: &Path, archive: &Path, since: SystemTime) -> Result<bool, String> {
    save_files::pack(&game_folders(dir, &save_files::top_folders(archive), &|t| t >= since)?, archive)
}

/// The save files in this game's sub-folders of `dir`: the ones it had `before` (they are in its
/// archive) plus every one with a file `wrote` says it changed (the game ran then, nothing else
/// did).
pub fn game_folders(dir: &Path, before: &BTreeSet<String>, wrote: &dyn Fn(SystemTime) -> bool) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut files = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(files) };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.file_type().is_ok_and(|t| t.is_dir()) || skipped(&name) {
            continue;
        }
        let mut sub = BTreeMap::new();
        walk(dir, &entry.path(), 1, &mut sub)?;
        let written = sub.values().any(|p| modified(p).is_some_and(wrote));
        if before.contains(&name) || written {
            if files.len() + sub.len() > MAX_FILES {
                return Err("The game's save folders hold too many files to sync".into());
            }
            files.append(&mut sub);
        }
    }
    Ok(files)
}

fn is_hex(name: &str, len: usize) -> bool {
    name.len() == len && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Which folder of a path is a Switch game's (its title id; `8...` are the system's own).
fn switch_title(name: &str) -> Option<usize> {
    let parts: Vec<&str> = name.split('/').collect();
    parts[..parts.len() - 1].iter().position(|p| is_hex(p, 16) && p.starts_with('0') && p.bytes().any(|b| b != b'0'))
}

/// Which of a ZIP's files belong in `dir`, and where. One Romora packed is taken as it is. In
/// another, the saves may sit below the folder's own name (`backup/USA/Card A/x.gci` for
/// `.../USA/Card A`): then only what is below it counts.
fn targets(contents: save_files::Contents, dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    if contents.packed {
        return contents.files.into_iter().map(|(name, bytes)| (dir.join(name), bytes)).collect();
    }
    let titles = || contents.files.iter().any(|(name, _)| switch_title(name).is_some());
    if dir.file_name().is_some_and(|n| is_hex(&n.to_string_lossy(), 32)) && titles() {
        // A Switch user's folder, whose name differs on every device: the game's is what counts.
        return contents.files.into_iter().filter_map(|(name, bytes)| Some((dir.join(name.split('/').skip(switch_title(&name)?).collect::<PathBuf>()), bytes))).collect();
    }
    let own: Vec<String> = dir.components().rev().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
    // How many of the folder's last names an entry's path has in a row, and what follows them.
    let below = |name: &str| {
        let parts: Vec<String> = name.split('/').map(str::to_lowercase).collect();
        (1..parts.len())
            .map(|end| (parts[..end].iter().rev().zip(&own).take_while(|(a, b)| a == b).count(), end))
            .filter(|(depth, _)| *depth > 0)
            .max_by_key(|(depth, end)| (*depth, std::cmp::Reverse(*end)))
    };
    let deepest = contents.files.iter().filter_map(|(name, _)| below(name)).map(|(depth, _)| depth).max();
    contents
        .files
        .into_iter()
        .filter_map(|(name, bytes)| {
            if deepest.is_some() {
                let (_, end) = below(&name).filter(|(depth, _)| Some(*depth) == deepest)?;
                return Some((dir.join(name.split('/').skip(end).collect::<PathBuf>()), bytes));
            }
            Some((save_files::existing(dir, &name).unwrap_or_else(|| dir.join(&name)), bytes))
        })
        .collect()
}

/// Before the game: puts the archive's files in `dir`. With `only_missing`, files already
/// there stay as they are. Returns how many it wrote.
pub fn unpack(archive: &Path, dir: &Path, only_missing: bool) -> Result<usize, String> {
    if !archive.exists() {
        return Ok(0);
    }
    put(save_files::read(archive)?, dir, only_missing)
}

/// Puts save files in `dir`, each where it belongs.
pub fn put(contents: save_files::Contents, dir: &Path, only_missing: bool) -> Result<usize, String> {
    let mut files = targets(contents, dir);
    if files.is_empty() {
        return Err("The save ZIP holds no saves".into());
    }
    if only_missing {
        files.retain(|(path, _)| !path.exists());
    }
    let placed: Vec<PathBuf> = files.iter().map(|(path, _)| path.clone()).collect();
    let n = save_files::place(files, false)?;
    for path in &placed {
        save_files::hide_tagged(path)?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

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
        assert_eq!(unpack(&archive, &other, false).unwrap(), 2);
        assert_eq!(std::fs::read(other.join("slot1/sub/game.dat")).unwrap(), b"progress");
        assert!(!other.join(".hidden").exists());
        assert_eq!(unpack(&archive, &other, false).unwrap(), 0, "the same files stay");
    }

    #[test]
    fn an_empty_folder_never_replaces_the_archive() {
        let port = tmp("empty");
        let archive = tmp("empty-saves").join("a.romora-saves.zip");
        assert!(!pack(&port, &archive).unwrap());
        assert!(!archive.exists());
    }

    #[test]
    fn the_archive_wins_whatever_the_file_times_say() {
        let (port, other) = (tmp("times-a"), tmp("times-b"));
        let archive = tmp("times-saves").join("a.romora-saves.zip");
        std::fs::write(port.join("save"), b"current").unwrap();
        assert!(pack(&port, &archive).unwrap());
        std::fs::write(other.join("save"), b"stale").unwrap();
        let future = SystemTime::now() + Duration::from_secs(86_400);
        std::fs::File::options().write(true).open(other.join("save")).unwrap().set_modified(future).unwrap();
        assert_eq!(unpack(&archive, &other, true).unwrap(), 0);
        assert_eq!(unpack(&archive, &other, false).unwrap(), 1);
        assert_eq!(std::fs::read(other.join("save")).unwrap(), b"current");
    }

    #[test]
    fn a_switch_save_of_another_user_lands_in_this_ones_folder() {
        let dir = Path::new("/nand/user/save/0000000000000000/11112222333344445555666677778888");
        let at = |name: &str| {
            let files = vec![(name.to_string(), Vec::new()), ("nand/system/save/8000000000000010/su/x".into(), Vec::new())];
            targets(save_files::Contents { files, packed: false }, dir).into_iter().map(|(p, _)| p.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/")).collect::<Vec<_>>()
        };
        for above in ["", "nand/user/save/0000000000000000/AAAABBBBCCCCDDDDEEEEFFFF00001111/", "AAAABBBBCCCCDDDDEEEEFFFF00001111/"] {
            assert_eq!(at(&format!("{above}01007EF00011E000/slot/a.sav")), ["01007EF00011E000/slot/a.sav"], "{above}");
        }
    }

    #[test]
    fn a_zip_made_elsewhere_lands_in_the_right_folder() {
        let place = |names: &[&str], existing: Option<&str>| {
            let card = tmp("foreign").join("data/USA/Card A");
            std::fs::create_dir_all(&card).unwrap();
            if let Some(name) = existing {
                std::fs::create_dir_all(card.join(name).parent().unwrap()).unwrap();
                std::fs::write(card.join(name), b"old").unwrap();
            }
            let files = names.iter().map(|n| (n.to_string(), Vec::new())).collect();
            targets(save_files::Contents { files, packed: false }, &card)
                .into_iter()
                .map(|(p, _)| p.strip_prefix(&card).unwrap().to_string_lossy().replace('\\', "/"))
                .collect::<Vec<_>>()
        };
        assert_eq!(place(&["zelda.gci"], None), ["zelda.gci"]);
        // The whole data folder zipped: this region's card only.
        assert_eq!(place(&["data/USA/Card A/z.gci", "data/EUR/Card A/z.gci", "data/config.json"], None), ["z.gci"]);
        assert_eq!(place(&["Card A/z.gci"], None), ["z.gci"]);
        // The game already has that file somewhere: it replaces it.
        assert_eq!(place(&["backup/slot/z.dat"], Some("slot/z.dat")), ["slot/z.dat"]);
        assert_eq!(place(&["z.dat"], Some("slot/z.dat")), ["slot/z.dat"]);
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
        assert_eq!(save_files::top_folders(&archive), BTreeSet::from(["ULUS10041".to_string()]));
        // Next session it writes a second folder; the first stays in its archive.
        let later = SystemTime::now() + Duration::from_secs(1);
        std::fs::write(emu.join("ULUS10041DATA/SYS.BIN"), b"new").unwrap();
        set_time(&emu.join("ULUS10041DATA/SYS.BIN"), later + Duration::from_secs(5));
        assert!(pack_game_folders(&emu, &archive, later).unwrap());
        assert_eq!(save_files::top_folders(&archive), BTreeSet::from(["ULUS10041".to_string(), "ULUS10041DATA".to_string()]));
        // Another device gets this game's folders and nothing else.
        let other = tmp("savedata-other");
        assert_eq!(unpack(&archive, &other, false).unwrap(), 2);
        assert!(other.join("ULUS10041/DATA.BIN").is_file() && !other.join("NPJH50017").exists());
    }
}
