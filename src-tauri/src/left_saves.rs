//! After a game switched playthrough, each program's own folder still holds the save of the one
//! it left. Played like that, the new playthrough would start from the old save and upload it as
//! its own. So a switch leaves a note in the game's save folder (`.romora-left.json`): which
//! save files the playthroughs it left had, and which programs' folders were made right since.
//!
//! Until a folder is made right nothing is collected from it. The next launch backs up this
//! game's saves there, checks the backup, removes them and puts the new playthrough's save in
//! place. What can't be tied to the game (another game's folder on a shared memory card or
//! memory stick) is never touched.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::save_files;

const NOTE: &str = ".romora-left.json";

/// What the playthroughs a game left had, on this device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Left {
    /// The save files in the game's save folder.
    #[serde(default)]
    files: BTreeSet<String>,
    /// The top folders inside each save archive: the game's own folders where games share one.
    #[serde(default)]
    folders: BTreeMap<String, BTreeSet<String>>,
    /// Programs' folders that hold the playthrough in use again.
    #[serde(default)]
    right: BTreeSet<String>,
    /// Unix seconds the game last started in a program that had no save folder yet: one that
    /// shows up with nothing older in it was made by that game.
    #[serde(default)]
    none_at: Option<u64>,
}

fn read_note(save_dir: &Path) -> Result<Option<Left>, String> {
    match std::fs::read(save_dir.join(NOTE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| format!("Could not read which playthrough the saves are from: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read which playthrough the saves are from: {e}")),
    }
}

fn store(save_dir: &Path, note: &Left) -> Result<(), String> {
    save_files::write(&save_dir.join(NOTE), &serde_json::to_vec(note).map_err(|e| e.to_string())?)
}

/// The game leaves its playthrough: every program's folder now holds another one's save. Call
/// it while the save folder still has the saves being left.
pub fn note(save_dir: &Path) -> Result<(), String> {
    let mut left = read_note(save_dir)?.unwrap_or_default();
    for (name, path) in crate::saves::local_files(save_dir) {
        if name.ends_with(save_files::ARCHIVE) {
            left.folders.entry(name).or_default().extend(save_files::top_folders(&path));
        } else {
            left.files.insert(name);
        }
    }
    left.right.clear();
    left.none_at = None;
    store(save_dir, &left)
}

impl Left {
    /// The note, when `place` (a program's folder) still holds another playthrough's save.
    /// None once it was made right, or when the game never switched.
    pub fn at(save_dir: &Path, place: &str) -> Result<Option<Self>, String> {
        Ok(read_note(save_dir)?.filter(|n| !n.right.contains(place)))
    }

    /// Whether an earlier playthrough had this save file.
    pub fn had_file(&self, name: &str) -> bool {
        self.files.iter().any(|f| f.eq_ignore_ascii_case(name))
    }

    /// Whether an earlier playthrough kept this folder in `archive`.
    pub fn had_folder(&self, archive: &str, folder: &str) -> bool {
        self.folders.get(archive).is_some_and(|f| f.contains(folder))
    }

    /// Whether this game's `files` in a program's folder are all from after it started there
    /// with no folder at all: then they are the new playthrough's.
    pub fn made_since(&self, files: &BTreeMap<String, PathBuf>) -> bool {
        let Some(at) = self.none_at.map(|s| UNIX_EPOCH + Duration::from_secs(s)) else { return false };
        files.values().all(|p| p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= at))
    }
}

/// `place` holds the playthrough in use from now on.
pub fn made_right(save_dir: &Path, place: &str) -> Result<(), String> {
    let Some(mut left) = read_note(save_dir)? else { return Ok(()) };
    let changed = left.right.insert(place.to_string()) | left.none_at.take().is_some();
    if changed { store(save_dir, &left) } else { Ok(()) }
}

/// The game starts in a program that has no save folder yet.
pub fn no_folder_yet(save_dir: &Path) -> Result<(), String> {
    let Some(mut left) = read_note(save_dir)? else { return Ok(()) };
    left.none_at = Some(SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs());
    store(save_dir, &left)
}

/// For a program whose saves Romora can't reach: it may start with another playthrough's save,
/// and the player has to know. None when the game never switched.
pub fn unreachable_note(save_dir: &Path, program: &str) -> Option<String> {
    let switched = !matches!(read_note(save_dir), Ok(None));
    switched.then(|| format!("{program} may start with the save of another playthrough: Romora can't reach its save folder. Nothing it saves is mixed into this one."))
}

/// What a game's save folder remembers besides its saves, to undo a switch that failed.
pub struct Before(Vec<(PathBuf, Option<Vec<u8>>)>);

impl Before {
    pub fn take(save_dir: &Path) -> Self {
        Self([NOTE, save_files::USED].iter().map(|n| save_dir.join(n)).map(|p| (p.clone(), std::fs::read(p).ok())).collect())
    }

    pub fn put_back(&self) -> Result<(), String> {
        for (path, bytes) in &self.0 {
            match bytes {
                Some(bytes) => save_files::write(path, bytes)?,
                None if path.exists() => std::fs::remove_file(path).map_err(|e| format!("Could not undo {}: {e}", path.display()))?,
                None => {}
            }
        }
        Ok(())
    }
}

/// Moves a game's `files` (name -> file) out of a program's folder into the game's backups:
/// packed as `archive`, or one by one. Nothing is removed before every backup was read back and
/// matches. Folders left empty below `roots` go too: some programs take an empty one for a
/// broken save. Returns what is gone, files first, then folders from the inside out.
pub fn move_to_backups(save_dir: &Path, archive: Option<&str>, files: &BTreeMap<String, PathBuf>, roots: &[&Path]) -> Result<Vec<PathBuf>, String> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    match archive {
        Some(archive) => {
            let packed = save_dir.join(format!(".{archive}.romora-left"));
            let _ = std::fs::remove_file(&packed);
            let kept = save_files::pack(files, &packed).and_then(|_| {
                let held: BTreeMap<String, Vec<u8>> = save_files::read(&packed)?.files.into_iter().collect();
                for (name, path) in files {
                    if held.get(name) != Some(&read(path)?) {
                        return Err(format!("{name} could not be backed up"));
                    }
                }
                keep(save_dir, archive, &read(&packed)?)
            });
            let _ = std::fs::remove_file(&packed);
            kept?;
        }
        None => {
            for (name, path) in files {
                keep(save_dir, name, &read(path)?)?;
            }
        }
    }
    let mut gone = Vec::new();
    for path in files.values() {
        std::fs::remove_file(path).map_err(|e| format!("Could not move {} to backups: {e}", path.display()))?;
        gone.push(path.clone());
    }
    let mut dirs: BTreeSet<PathBuf> = files.values().flat_map(|p| p.ancestors().skip(1).take_while(|d| roots.iter().any(|r| d.starts_with(r)) && !roots.contains(d)).map(Path::to_path_buf)).collect();
    while let Some(dir) = dirs.pop_last() {
        // Only an empty folder can be removed like this.
        if std::fs::remove_dir(&dir).is_ok() {
            gone.push(dir);
        }
    }
    Ok(gone)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))
}

fn keep(save_dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    crate::saves::back_up_beside(save_dir, name, bytes)?;
    if crate::saves::backed_up_beside(save_dir, name, bytes) { Ok(()) } else { Err(format!("{name} could not be backed up")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-left-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_place_is_another_playthroughs_until_made_right() {
        let d = tmp("note");
        assert!(Left::at(&d, "a").unwrap().is_none(), "never switched");
        assert!(unreachable_note(&d, "X").is_none());
        made_right(&d, "a").unwrap();
        assert!(!d.join(NOTE).exists(), "nothing to note without a switch");
        std::fs::write(d.join("Game.sav"), b"1").unwrap();
        note(&d).unwrap();
        assert!(Left::at(&d, "a").unwrap().unwrap().had_file("game.SAV"));
        made_right(&d, "a").unwrap();
        assert!(Left::at(&d, "a").unwrap().is_none() && Left::at(&d, "b").unwrap().is_some());
        // The next switch leaves every place behind again, and remembers the older names.
        std::fs::rename(d.join("Game.sav"), d.join("Other.sav")).unwrap();
        note(&d).unwrap();
        let left = Left::at(&d, "a").unwrap().unwrap();
        assert!(left.had_file("Game.sav") && left.had_file("Other.sav"));
        // A note that can't be read never counts as "nothing to do".
        std::fs::write(d.join(NOTE), b"{").unwrap();
        assert!(Left::at(&d, "a").is_err() && unreachable_note(&d, "X").is_some());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_folder_the_game_made_itself_is_its_own() {
        let d = tmp("fresh");
        note(&d).unwrap();
        let save = d.join("made.sav");
        std::fs::write(&save, b"x").unwrap();
        let files = BTreeMap::from([("made.sav".to_string(), save.clone())]);
        assert!(!Left::at(&d, "a").unwrap().unwrap().made_since(&files), "not known to be new");
        no_folder_yet(&d).unwrap();
        // The game makes it after that start.
        std::fs::write(&save, b"new").unwrap();
        assert!(Left::at(&d, "a").unwrap().unwrap().made_since(&files));
        std::fs::File::options().write(true).open(&save).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(5)).unwrap();
        assert!(!Left::at(&d, "a").unwrap().unwrap().made_since(&files), "older than that start");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn nothing_is_removed_without_a_backup() {
        let (d, program) = (tmp("backup"), tmp("backup-program"));
        std::fs::create_dir_all(program.join("ULUS1/sub")).unwrap();
        std::fs::create_dir_all(program.join("OTHER")).unwrap();
        for f in ["ULUS1/sub/a", "ULUS1/b", "OTHER/c"] { std::fs::write(program.join(f), f).unwrap(); }
        let mine: BTreeMap<_, _> = ["ULUS1/sub/a", "ULUS1/b"].iter().map(|f| (f.to_string(), program.join(f))).collect();
        // The backups folder can't be made: everything stays.
        std::fs::write(d.join(crate::saves::LOCAL_BACKUPS), b"in the way").unwrap();
        assert!(move_to_backups(&d, Some("psp.romora-saves.zip"), &mine, &[&program]).is_err());
        assert!(mine.values().all(|p| p.is_file()));
        std::fs::remove_file(d.join(crate::saves::LOCAL_BACKUPS)).unwrap();
        let gone = move_to_backups(&d, Some("psp.romora-saves.zip"), &mine, &[&program]).unwrap();
        assert_eq!(gone, [program.join("ULUS1/b"), program.join("ULUS1/sub/a"), program.join("ULUS1/sub"), program.join("ULUS1")]);
        assert!(program.join("OTHER/c").is_file() && !program.join("ULUS1").exists());
        assert_eq!(std::fs::read_dir(d.join(crate::saves::LOCAL_BACKUPS).join("psp.romora-saves.zip")).unwrap().count(), 1);
        for dir in [d, program] { std::fs::remove_dir_all(dir).ok(); }
    }
}
