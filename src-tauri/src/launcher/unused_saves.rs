//! Saves the player has that the program starting wouldn't use by itself: which of them needs
//! an answer before Play, and what Play does with the ones that are settled.

use std::path::Path;

use tauri::{AppHandle, Manager};

use crate::catalog::{self, Build, Kind, Manifest, SaveMatching};
use crate::library::{GameFile, Library};
use crate::save_files;
use crate::save_match::{self, Unused, Wants};
use crate::storage::Place;

/// How the way a game is played keeps its saves.
pub(super) struct Keeps {
    /// The archive they travel in, for programs that keep a folder of files.
    archive: Option<String>,
    /// Files that aren't ZIPs can go in as they are.
    loose: bool,
    wants: Option<Wants>,
    declared: Vec<String>,
    by_name: bool,
}

pub(super) async fn keeps(app: &AppHandle, game: &GameFile, m: &Manifest) -> Keeps {
    let platform = catalog::current_platform();
    let own = super::bridge::location(&m.saves, platform, &game.platform);
    Keeps {
        archive: super::archive_for(app, game, m).await,
        loose: own.is_none_or(|l| l.matching != SaveMatching::GameFolders),
        wants: save_match::wants(&catalog::all(), m, platform, &save_match::game_of(game)),
        declared: save_match::declared(m, own.map(|l| l.path.as_str())),
        by_name: m.kind == Kind::Emulator && super::names_saves_after_game(m, &game.platform),
    }
}

impl Keeps {
    fn undecided(&self, saves_root: &Path, game: &GameFile, m: &Manifest) -> Option<Unused> {
        match &self.archive {
            Some(archive) => save_match::undecided(saves_root, &game.save_dir.join(archive), self.loose, self.wants.as_ref(), &self.declared),
            None if self.by_name => {
                let catalog = catalog::all();
                save_match::undecided_file(saves_root, &game.save_dir, &game.path, &|ext| crate::save_formats::reads(&catalog, m, &game.platform, ext))
            }
            None => None,
        }
    }
}

/// What the player has to choose before the game starts, if anything.
pub(super) async fn question(app: &AppHandle, game: &GameFile, m: &Manifest, build: Option<&Build>) -> Option<Unused> {
    // A program with Handoff takes and gives its saves itself.
    #[cfg(not(target_os = "android"))]
    let dir = super::install_dir_of(app, &m.id);
    #[cfg(target_os = "android")]
    let dir = Some(std::path::PathBuf::new());
    if let (Some(dir), Some(build)) = (dir, build) {
        if super::handoff::locate(app, m, build, &dir).await.is_some_and(|h| h.game_saves(m, game).is_some()) {
            return None;
        }
    }
    let root = app.state::<Library>().folder(Place::Saves);
    keeps(app, game, m).await.undecided(&root, game, m)
}

/// Before the program gets the game's save: brings in the one to play with. Returns notes for
/// the player.
pub(super) async fn bring_in(app: &AppHandle, game: &GameFile, m: &Manifest) -> Result<Vec<String>, String> {
    let root = app.state::<Library>().folder(Place::Saves);
    let keeps = keeps(app, game, m).await;
    let mut notes = Vec::new();
    if let Some(wants) = &keeps.wants {
        let held = crate::saves::SYNC_LOCK.lock().await;
        let brought = save_match::bring_in(&root, &game.save_dir, wants)?;
        drop(held);
        if let (true, Some(from)) = (brought.shared, &brought.from) {
            let all = catalog::all();
            let whose = crate::save_formats::program(&all, None, &game.platform, from).map_or(from.as_str(), |p| p.name.as_str());
            notes.push(format!("{} continues from your {whose} save.", m.name));
        }
        if let Some(file) = &brought.unfit {
            notes.push(no_use(file, &m.name));
        }
    }
    if keeps.archive.is_some() && keeps.undecided(&root, game, m).is_some_and(|u| u.current_at.is_some()) {
        notes.push(waiting());
    }
    Ok(notes)
}

/// Once an emulator that reads one file has the game's save: what lies beside it was seen, so
/// only a file that arrives later is asked about.
pub(super) async fn seen(app: &AppHandle, game: &GameFile, m: &Manifest) -> Result<Option<String>, String> {
    let keeps = keeps(app, game, m).await;
    if keeps.archive.is_some() || !keeps.by_name {
        return Ok(None);
    }
    let root = app.state::<Library>().folder(Place::Saves);
    if keeps.undecided(&root, game, m).is_some() {
        return Ok(Some(waiting()));
    }
    let catalog = catalog::all();
    let reads = |ext: &str| crate::save_formats::reads(&catalog, m, &game.platform, ext);
    let files: Vec<_> = save_files::others(&game.save_dir).into_iter().filter(|p| crate::saves::holds_save_for(p, &game.path, &reads)).collect();
    if !files.is_empty() {
        save_files::note(&game.save_dir, &files)?;
    }
    Ok(None)
}

pub(super) fn no_use(file: &str, program: &str) -> String {
    format!("{file} holds no save {program} can use, so it wasn't put in. The file is still in the game's saves.")
}

fn waiting() -> String {
    "A save you added isn't used yet: pick it in the game's saves to play with it.".into()
}
