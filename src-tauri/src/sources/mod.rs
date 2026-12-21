//! Where games come from. A RomM server and a folder on this device are two
//! implementations of [`RomSource`]; the library commands and the launcher only talk to
//! the trait, so adding another source never touches them.

pub mod artwork;
pub mod folder;
pub mod layout;
pub mod romm;
pub mod registry;
pub mod saf;

use std::path::PathBuf;

use serde::Serialize;

use crate::config::{LibrarySource, SourceConfig};
use crate::library::Library;
use crate::romm::Details;

/// One game as the library grid shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Game {
    pub id: String,
    pub name: String,
    /// RomM platform slug (`snes`, `psx`), also for folder games.
    pub platform: String,
    pub platform_name: String,
    /// IGDB game id, when RomM matched the game: the UI finds its ports by it too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub igdb: Option<u64>,
    pub size: u64,
    /// Cached cover on disk, if already fetched. Otherwise call `game_cover`.
    pub cover: Option<String>,
    pub has_cover: bool,
    pub downloaded: bool,
    /// Can be removed from this device (RomM downloads only, never the player's own folder).
    pub deletable: bool,
    /// Unix seconds of the last time it was played, here or (for RomM) on any device.
    /// The grids put the most recently played first.
    pub last_played: Option<i64>,
    /// Known only through its save on RomM: the game itself isn't in the library.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub save_only: bool,
}

/// Everything the launcher needs to know about one game on this device.
#[derive(Debug, Clone)]
pub struct GameFile {
    pub id: String,
    pub title: String,
    /// RomM platform slug.
    pub platform: String,
    pub sha1: Option<String>,
    /// The file to launch: the ROM, or the main file of a multi-file game (or where the
    /// ROM will be, once downloaded).
    pub path: PathBuf,
    pub downloaded: bool,
    /// The game's own save folder, which save sync keeps in step with RomM.
    pub save_dir: PathBuf,
    /// RetroAchievements game id, when RomM has matched the game.
    pub ra_id: Option<u64>,
    /// IGDB game id, when RomM has matched the game: finds its ports whatever the title says.
    pub igdb: Option<u64>,
}

/// A place games come from.
#[allow(async_fn_in_trait)] // Only used through the `Source` enum, never as `dyn`.
pub trait RomSource {
    /// Every game. `refresh` asks the source again instead of using what it already knows.
    async fn games(&self, lib: &Library, refresh: bool) -> Result<Vec<Game>, String>;
    /// One game's files on this device.
    async fn game_file(&self, lib: &Library, id: &str) -> Result<GameFile, String>;
    /// The game's cover at about the size the view shows it, copied into Romora's cache.
    async fn cover(&self, lib: &Library, id: &str, size: artwork::ArtSize) -> Result<Option<PathBuf>, String>;
    /// Description, rating and the like for the info panel. Play time is added by the caller.
    async fn details(&self, lib: &Library, id: &str) -> Result<Details, String>;
}

/// The source the player set up. An enum rather than `dyn RomSource` so the async
/// methods stay `Send` for Tauri commands.
pub enum Source {
    Romm(romm::RommSource),
    Folder(folder::FolderSource),
    SafFolder(saf::SafFolderSource),
}

impl Source {
    pub fn from_config(source: &SourceConfig) -> Self {
        match &source.source {
            LibrarySource::Romm(auth) => Source::Romm(romm::RommSource::new(source.id.clone(), source.legacy_ids, auth.clone())),
            LibrarySource::Local { path } => Source::Folder(folder::FolderSource::new(path.clone(), source.id.clone(), source.legacy_ids)),
            LibrarySource::Downloaded { path } => Source::Folder(folder::FolderSource::downloaded(path.clone(), source.id.clone(), source.legacy_ids)),
            LibrarySource::SafFolder { uri, label } => Source::SafFolder(saf::SafFolderSource { id: source.id.clone(), uri: uri.clone(), label: label.clone(), legacy_ids: source.legacy_ids }),
        }
    }

    pub fn id(&self) -> &str {
        match self { Source::Romm(s) => &s.id, Source::Folder(s) => &s.id, Source::SafFolder(s) => &s.id }
    }

    pub fn is_legacy(&self) -> bool {
        match self { Source::Romm(s) => s.legacy_ids, Source::Folder(s) => s.legacy_ids, Source::SafFolder(s) => s.legacy_ids }
    }

    /// A picture the source keeps on its own server (a RomM screenshot from `Details`), as a
    /// `data:` address for the slideshow: fetched when shown, never written to disk.
    pub async fn picture(&self, lib: &Library, path: &str) -> Result<Option<String>, String> {
        match self {
            Source::Romm(s) => s.picture(lib, path).await.map(Some),
            Source::Folder(_) | Source::SafFolder(_) => Ok(None),
        }
    }
}

impl RomSource for Source {
    async fn games(&self, lib: &Library, refresh: bool) -> Result<Vec<Game>, String> {
        match self {
            Source::Romm(s) => s.games(lib, refresh).await,
            Source::Folder(s) => s.games(lib, refresh).await,
            Source::SafFolder(s) => s.games(lib, refresh).await,
        }
    }

    async fn game_file(&self, lib: &Library, id: &str) -> Result<GameFile, String> {
        match self {
            Source::Romm(s) => s.game_file(lib, id).await,
            Source::Folder(s) => s.game_file(lib, id).await,
            Source::SafFolder(s) => s.game_file(lib, id).await,
        }
    }

    async fn cover(&self, lib: &Library, id: &str, size: artwork::ArtSize) -> Result<Option<PathBuf>, String> {
        match self {
            Source::Romm(s) => s.cover(lib, id, size).await,
            Source::Folder(s) => s.cover(lib, id, size).await,
            Source::SafFolder(s) => s.cover(lib, id, size).await,
        }
    }

    async fn details(&self, lib: &Library, id: &str) -> Result<Details, String> {
        match self {
            Source::Romm(s) => s.details(lib, id).await,
            Source::Folder(s) => s.details(lib, id).await,
            Source::SafFolder(s) => s.details(lib, id).await,
        }
    }
}

/// The save folder name for a ROM file name, the same rule for RomM and folder games so a
/// folder game and its RomM twin share saves: the file name without its extension.
pub fn save_folder_name(file_name: &str, is_folder: bool) -> String {
    let name = crate::library::sanitize(file_name);
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() <= 4 && !is_folder => stem.to_string(),
        _ => name,
    }
}
