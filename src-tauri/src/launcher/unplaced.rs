//! A save that never got into the program that plays the game. Some programs only make their
//! save folder the first time they run, or have to be allowed to share it, so the game can start
//! without the save Romora holds. What it saves then is a new save beside the good one, not
//! progress on it. The same goes for a save that arrived while the game was open, and for an app
//! that was uninstalled since. Such a new save never just takes the other's place: with the
//! other one on RomM it becomes a conflict, which the player settles like any other; else the
//! save Romora holds stays and the new one goes to the game's backups.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::library::{GameFile, Library};
use crate::saves;

/// Whether the save `file` (with these bytes) in the game's save folder may be replaced by one
/// that isn't its progress: only when the player is asked which of the two to keep.
pub type Asks<'a> = &'a dyn Fn(&str, &[u8]) -> Result<bool, String>;

/// Settles `name` in `save_dir` against `new`, what the program holds. Both exist and one of
/// them is in the backups when this returns true (`new` replaces it) or false (it stays).
pub fn settle(save_dir: &Path, name: &str, new: &[u8], asks: Asks) -> Result<bool, String> {
    let path = save_dir.join(name);
    let held = std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let keep = |bytes: &[u8]| match saves::back_up_beside(save_dir, name, bytes) {
        Ok(()) if saves::backed_up_beside(save_dir, name, bytes) => Ok(()),
        Ok(()) => Err(format!("{name} could not be backed up")),
        Err(e) => Err(e),
    };
    // Before anything else: from here on either of them can be the one that is replaced.
    keep(&held)?;
    if asks(name, &held)? {
        log::info!("saves: {name} was never in the program, which has another; the player is asked");
        return Ok(true);
    }
    keep(new)?;
    log::info!("saves: {name} was never in the program, which has another; that one is in the backups");
    Ok(false)
}

/// Where a game's saves are on RomM, as far as this device knows.
#[derive(Debug, Clone)]
pub struct OnRomm {
    pub root: PathBuf,
    /// The game there; None when its saves stay on this device.
    pub game: Result<Option<i64>, String>,
}

impl OnRomm {
    /// `_held`: [`OnRomm::asks`] changes the sync records, so no sync may be running.
    pub async fn of(app: &AppHandle, game: &GameFile, _held: &saves::SyncHeld) -> Self {
        let lib = app.state::<Library>();
        let id = match lib.rom(&game.id) {
            _ if !lib.saves_on_romm() => Ok(None),
            Ok(rom) => Ok(Some(rom.id)),
            Err(_) => saves::synced_rom(&lib, &game.id).await.map(|rom| rom.map(|r| r.id)),
        };
        Self { root: lib.folder(crate::storage::Place::Saves), game: id }
    }

    /// Makes the next sync ask about `file`, when RomM has exactly the save this device has now:
    /// forgetting that the two were in step leaves two different saves and no history between
    /// them. False when RomM isn't known to have it.
    pub fn asks(&self, file: &str, held: &[u8]) -> Result<bool, String> {
        let Some(id) = self.game.clone()? else { return Ok(false) };
        let mut records = saves::load_records(&self.root);
        let key = format!("{id}/{file}");
        if !records.get(&key).is_some_and(|r| !r.local_only && r.sha1 == saves::sha1_hex(held)) {
            return Ok(false);
        }
        records.remove(&key);
        saves::save_records(&self.root, &records)?;
        Ok(true)
    }
}

/// What the player has to know when a game starts in `program` without the save Romora holds,
/// because the program has no save folder yet. None when there is no such save.
pub fn note(save_dir: &Path, program: &str, on_romm: bool) -> Option<String> {
    let then = match on_romm {
        true => "If you save before that, Romora asks which save to keep",
        false => "Anything you save before that goes to this game's backups",
    };
    saves::has_save(save_dir).then(|| format!("Your save isn't in {program} yet: it only makes its save folder when a game runs. Close it once it has started, then press Play again to continue your save. {then}."))
}

/// What the player has to know when a save of `title` only went to the backups (see [`settle`]).
pub fn kept_aside(title: &str) -> String {
    format!("{title} had a new save that didn't go on from the one in Romora. It is in the game's backups; the save in use stays as it was.")
}

/// `asks`, noting in `aside` when the answer leaves a new save in the backups only.
pub fn noting<'a>(asks: Asks<'a>, aside: &'a std::sync::atomic::AtomicBool) -> impl Fn(&str, &[u8]) -> Result<bool, String> + 'a {
    move |file, held| {
        let asked = asks(file, held)?;
        aside.fetch_or(!asked, std::sync::atomic::Ordering::Relaxed);
        Ok(asked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_kept_only_in_the_backups_is_never_kept_quiet() {
        let aside = std::sync::atomic::AtomicBool::new(false);
        assert!(noting(&|_, _| Ok(true), &aside)("a.sav", b"x").unwrap());
        assert!(!aside.load(std::sync::atomic::Ordering::Relaxed), "the player is asked");
        assert!(!noting(&|_, _| Ok(false), &aside)("a.sav", b"x").unwrap());
        assert!(noting(&|_, _| Ok(true), &aside)("b.sav", b"x").unwrap());
        assert!(aside.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn the_player_hears_of_a_save_that_is_not_in_the_program_yet() {
        let dir = std::env::temp_dir().join(format!("romora-unplaced-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(note(&dir, "Eden", true), None, "a first game");
        std::fs::write(dir.join("switch-saves.romora-saves.zip"), b"x").unwrap();
        assert!(note(&dir, "Eden", true).unwrap().contains("asks which save to keep"));
        assert!(note(&dir, "Eden", false).unwrap().contains("backups"));
        std::fs::remove_dir_all(dir).ok();
    }
}
