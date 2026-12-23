//! Where the app that plays a game keeps its saves, as Romora reaches it. One answer for
//! before the game (its save is put there) and after it (progress is collected from there).

use std::path::Path;

use tauri::AppHandle;

use super::app_folders::{self, AppFolder};
use super::bridge::{self, Bridge, Where};
use crate::catalog::{self, Manifest};
use crate::library::GameFile;
use crate::platform::{applications, patched};

/// A game's save folder on this device.
pub(super) struct SaveFolder {
    pub bridge: Bridge,
    /// Android: the app's own storage that `bridge` is Romora's copy of.
    app_folder: Option<AppFolder>,
}

pub(super) enum Located {
    At(SaveFolder),
    /// Not reachable until the player does something, which this tells them.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    NotYet(String),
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
    let unreachable = |e: String| format!("Saves from {} could not be reached: {e}", m.name);

    if let Some(folder) = app_folders::open_patched(app, &m.saves, platform, &game.platform, &package, &game.id).map_err(unreachable)? {
        let own = folder.own();
        return Ok(match bridge::folder(&m.saves, platform, &Where { app_files: Some(&own), ..at }) {
            Some(bridge) => {
                let in_app = bridge.dir.starts_with(&folder.copy);
                Located::At(SaveFolder { bridge, app_folder: in_app.then_some(folder) })
            }
            None => Located::Nowhere,
        });
    }
    if let Some(loc) = bridge::pick(&m.saves, platform, &game.platform, false).filter(|l| l.provider.is_some()) {
        return match app_folders::open(app, loc, &package, ask) {
            Ok(Some(folder)) => Ok(match bridge::folder(&m.saves, platform, &Where { provider: Some(&folder.copy), ..at }) {
                Some(bridge) => Located::At(SaveFolder { bridge, app_folder: Some(folder) }),
                None => Located::Nowhere,
            }),
            Ok(None) => Ok(Located::NotYet(format!(
                "Saves from {} sync once you let Romora see its folder: press Play again and choose \"Use this folder\".",
                m.name
            ))),
            // The app may only make its folder the first time it runs.
            Err(e) if ask => Ok(Located::NotYet(unreachable(e))),
            Err(e) => Err(unreachable(e)),
        };
    }
    if let Some(bridge) = bridge::folder(&m.saves, platform, &at) {
        return Ok(Located::At(SaveFolder { bridge, app_folder: None }));
    }
    if let Some(pick) = bridge::unpicked(&m.saves, platform, &at) {
        // Its save folder is one the player picks in the app; until then saves stay there.
        return Ok(Located::NotYet(format!(
            "Saves from {} sync once you choose \"{}\" as its folder when it asks (or in its settings).",
            m.name,
            bridge::pick_label(&pick, shared.as_deref())
        )));
    }
    if bridge::pick(&m.saves, platform, &game.platform, true).is_some() && patched::is_foreign(app, &package)? {
        return Ok(Located::NotYet(format!(
            "Saves from {} stay on this device: this copy wasn't installed by Romora. To sync them, back them up and reinstall it from its page in the Store.",
            m.name
        )));
    }
    Ok(Located::Nowhere)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
impl SaveFolder {
    /// Before the game: puts its current save where the app reads it.
    pub fn put_in_place(&self, app: &AppHandle, game: &GameFile) -> Result<(), String> {
        let placed = bridge::put_in_place(&game.save_dir, &self.bridge, &game.path)?;
        let Some(folder) = &self.app_folder else { return Ok(()) };
        folder.push(app, placed).inspect_err(|_| {
            if let Err(e) = bridge::forget_placed(&game.save_dir, &self.bridge.dir) {
                log::warn!("game {}: could not note that its save didn't reach the app: {e}", game.id);
            }
        })
    }
}
