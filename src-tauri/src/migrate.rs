//! Moves Romora's folders over when the app id changes.
//!
//! The app id names the folders that hold settings, play records, saves, default downloads,
//! installed emulators and the web view's own storage. It changed from `dev.romora.app` to
//! `com.ensapra.romora`, so on the first start with the new id each old folder is renamed to
//! the new name and a link is left at the old path. Absolute paths saved in config files and
//! in emulators' own settings keep working through that link. Nothing is deleted or copied.
//!
//! Desktop only: on Android a new id is a separate app with its own sandbox.

use std::io;
use std::path::{Path, PathBuf};

/// App ids Romora used before, oldest first.
const OLD_IDS: &[&str] = &["dev.romora.app"];

/// Run before the app starts, so nothing has created or opened the new folders yet.
pub fn old_folders(identifier: &str) {
    let mut bases: Vec<PathBuf> =
        [dirs::config_dir(), dirs::data_dir(), dirs::data_local_dir(), dirs::cache_dir()].into_iter().flatten().collect();
    // On Windows the config and data folders are the same, and so are local data and cache.
    bases.sort();
    bases.dedup();
    for base in &bases {
        for old in OLD_IDS.iter().filter(|old| **old != identifier) {
            if let Err(e) = move_folder(&base.join(old), &base.join(identifier)) {
                eprintln!("Could not move {} to {identifier}: {e}", base.join(old).display());
            }
        }
    }
}

/// What `move_folder` did, for tests.
#[derive(Debug, PartialEq)]
enum Moved {
    /// Nothing to move, or the new folder exists already.
    Nothing,
    /// Renamed, with a link at the old path.
    Renamed,
    /// The old folder could not be renamed (an old copy still running, say), so the new path
    /// is a link to it.
    Linked,
}

fn move_folder(old: &Path, new: &Path) -> io::Result<Moved> {
    // `exists` follows links, so a broken link at the new path is not taken for a folder.
    if new.exists() || new.symlink_metadata().is_ok() || old.symlink_metadata().map_or(true, |m| !m.is_dir()) {
        return Ok(Moved::Nothing);
    }
    if std::fs::rename(old, new).is_ok() {
        if link(new, old).is_ok() {
            return Ok(Moved::Renamed);
        }
        // Without the link, saved absolute paths would point at nothing: put it back.
        std::fs::rename(new, old)?;
    }
    link(old, new)?;
    Ok(Moved::Linked)
}

/// Makes `at` a link to the folder `target`. On Windows that is a junction, which needs no
/// administrator rights or developer mode.
fn link(target: &Path, at: &Path) -> io::Result<()> {
    #[cfg(windows)]
    return junction::create(target, at);
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, at);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("romora-migrate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn renames_and_leaves_a_link() {
        let dir = scratch("rename");
        let (old, new) = (dir.join("dev.romora.app"), dir.join("com.ensapra.romora"));
        std::fs::create_dir_all(old.join("roms")).unwrap();
        std::fs::write(old.join("config.json"), "{}").unwrap();

        assert_eq!(move_folder(&old, &new).unwrap(), Moved::Renamed);
        assert!(new.symlink_metadata().unwrap().is_dir());
        assert_eq!(std::fs::read_to_string(new.join("config.json")).unwrap(), "{}");
        // The old path still reaches the same files.
        assert_eq!(std::fs::read_to_string(old.join("config.json")).unwrap(), "{}");
        assert!(old.join("roms").is_dir());

        // A second start changes nothing.
        assert_eq!(move_folder(&old, &new).unwrap(), Moved::Nothing);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn leaves_an_existing_new_folder_alone() {
        let dir = scratch("existing");
        let (old, new) = (dir.join("old"), dir.join("new"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("config.json"), "new").unwrap();

        assert_eq!(move_folder(&old, &new).unwrap(), Moved::Nothing);
        assert_eq!(std::fs::read_to_string(new.join("config.json")).unwrap(), "new");
        assert!(old.symlink_metadata().unwrap().is_dir());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn nothing_to_move() {
        let dir = scratch("none");
        assert_eq!(move_folder(&dir.join("old"), &dir.join("new")).unwrap(), Moved::Nothing);
        assert!(!dir.join("new").exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}
