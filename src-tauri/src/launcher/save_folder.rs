//! Where the app that plays a game keeps its saves, as Romora reaches it. One answer for
//! before the game (its save is put there) and after it (progress is collected from there).

use std::path::Path;

use tauri::AppHandle;

use super::app_folders::{self, AppFolder};
use super::bridge::{self, Bridge, Put, Where};
use crate::catalog::{self, Manifest};
use crate::library::GameFile;
use crate::platform::{applications, patched};

/// Where a game's saves are on this device: one place, or two for an app that may use either
/// (see `bridge::folders`), the likeliest first.
pub(super) struct SaveFolder {
    pub places: Vec<Place>,
}

pub(super) struct Place {
    pub bridge: Bridge,
    /// Android: the app's own storage that `bridge` is Romora's copy of.
    app_folder: Option<AppFolder>,
}

pub(super) enum Located {
    At(SaveFolder),
    /// Not reachable until the player does something, which this tells them.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    NotYet(String),
    /// The app wasn't installed by Romora, so its own folders are locked, and reinstalling it
    /// empties them: its saves never come within reach. This tells the player.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    Foreign(String),
    /// The app hasn't made its save folder yet, so it holds no save either; with what the player
    /// has to do about it, if anything.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    NoFolderYet(Option<String>),
    /// The entry gives no save folder Romora can reach here.
    Nowhere,
}

/// Finds where `m` keeps `game`'s saves. Saves in the app's own storage are pulled into
/// Romora's copy first. Before the game (`ask`), Android's folder picker opens for an app that
/// shares its folder and wasn't allowed yet.
///
/// An error means the saves are there but couldn't be read: starting the game now, or taking
/// what is on this device for the newest save, could lose progress.
pub(super) fn locate(app: &AppHandle, m: &Manifest, game: &GameFile, ask: bool) -> Result<Located, String> {
    let platform = catalog::current_platform();
    // Without "All files access" there is no shared folder: saves there just stay on this device.
    let shared = applications::shared_root(app);
    let at = Where {
        install: Path::new(""),
        program_dir: Path::new(""),
        rom: &game.path,
        system: &game.platform,
        shared: shared.as_deref(),
        provider: None,
        app_files: None,
    };
    let package = app_folders::package(app, m, platform).unwrap_or_default();
    // An entry with a folder in reach that isn't there yet, against one without any.
    let missing = |own: bool| {
        let there = |l: &crate::catalog::SaveLocation| l.in_app_files() || l.provider.is_some() || shared.is_some();
        let listed = own.then(|| bridge::pick(&m.saves, platform, &game.platform, true)).flatten().or_else(|| bridge::pick(&m.saves, platform, &game.platform, false));
        if listed.is_some_and(there) { Located::NoFolderYet(None) } else { Located::Nowhere }
    };
    let unreachable = |e: String| format!("Saves from {} could not be reached: {e}", m.name);

    if let Some(folder) = app_folders::open_patched(app, &m.saves, platform, &game.platform, &package, &game.id).map_err(unreachable)? {
        let own = folder.own();
        let mut folder = Some(folder);
        let places: Vec<Place> = bridge::folders(&m.saves, platform, &Where { app_files: Some(&own), ..at })
            .into_iter()
            .map(|bridge| {
                let in_app = folder.as_ref().is_some_and(|f| bridge.dir.starts_with(&f.copy));
                Place { app_folder: if in_app { folder.take() } else { None }, bridge }
            })
            .collect();
        return if places.is_empty() { Ok(missing(true)) } else { at_places(app, game, &package, places) };
    }
    if let Some(loc) = bridge::pick(&m.saves, platform, &game.platform, false).filter(|l| l.provider.is_some()) {
        return match app_folders::open(app, loc, &package, ask) {
            Ok(Some(folder)) => match bridge::folder(&m.saves, platform, &Where { provider: Some(&folder.copy), ..at }) {
                Some(bridge) => at_places(app, game, &package, vec![Place { bridge, app_folder: Some(folder) }]),
                None => Ok(missing(false)),
            },
            Ok(None) => Ok(Located::NotYet(format!(
                "Saves from {} sync once you let Romora see its folder: press Play again and choose \"Use this folder\".",
                m.name
            ))),
            // The app may only make its folder the first time it runs.
            // After changing playthrough it would start with the other one's save, though.
            Err(e) if ask && crate::left_saves::unreachable_note(&game.save_dir, &m.name).is_none() => Ok(Located::NotYet(unreachable(e))),
            Err(e) => Err(unreachable(e)),
        };
    }
    if let Some(bridge) = bridge::folder(&m.saves, platform, &at) {
        return at_places(app, game, &package, vec![Place { bridge, app_folder: None }]);
    }
    if let Some(pick) = bridge::unpicked(&m.saves, platform, &at) {
        // Its save folder is one the player picks in the app; until then saves stay there.
        return Ok(Located::NoFolderYet(Some(format!(
            "Saves from {} sync once you choose \"{}\" as its folder when it asks (or in its settings).",
            m.name,
            bridge::pick_label(&pick, shared.as_deref())
        ))));
    }
    if bridge::pick(&m.saves, platform, &game.platform, true).is_some() && patched::is_foreign(app, &package)? {
        return Ok(Located::Foreign(format!(
            "Saves from {} stay on this device: this copy wasn't installed by Romora. To sync them, back them up and reinstall it from its page in the Store.",
            m.name
        )));
    }
    Ok(missing(false))
}

/// The places found. What was put in an app's own storage is forgotten once that app was
/// installed anew.
fn at_places(app: &AppHandle, game: &GameFile, package: &str, places: Vec<Place>) -> Result<Located, String> {
    if let Some(own) = places.iter().find(|p| p.app_folder.is_some()) {
        if let Some(installed) = applications::installed_at(app, package) {
            bridge::forget_if_reinstalled(&game.save_dir, &own.bridge.dir, installed)?;
        }
    }
    Ok(Located::At(SaveFolder { places }))
}

impl SaveFolder {
    /// Before the game: puts its current save where the app reads it. Returns what the player
    /// has to know.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn put_in_place(&self, app: &AppHandle, game: &GameFile, program: &str) -> Result<Vec<String>, String> {
        let mut notes = Vec::new();
        for place in &self.places {
            let put: Put = bridge::put_through(&game.save_dir, &place.bridge, &game.path, |put| match &place.app_folder {
                Some(folder) => folder.push(app, put),
                None => Ok(()),
            })?;
            notes.extend(put.note(program));
        }
        Ok(notes)
    }

    /// The order to bring progress back in: an app moves on from its own folder to the picked
    /// one, so what is in the latter goes last.
    pub fn oldest_first(&self) -> impl Iterator<Item = &Place> {
        self.places.iter().rev()
    }
}
