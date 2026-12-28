//! Where a program keeps its saves, and in which format.

use serde::{Deserialize, Serialize};

/// Emulators: the file a console's in-game save goes in, and its layout. Two emulators with
/// the same `format` for a console can use each other's saves; Romora renames the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFormat {
    /// RomM platform slugs.
    pub systems: Vec<String>,
    /// File extension without the dot, e.g. `sav`, `srm`, `SaveRAM`.
    pub ext: String,
    /// Layout id. `raw`: the cartridge's save memory as it is, which most emulators read.
    pub format: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SaveLocation {
    pub platform: String,
    /// The folder. `{found}` is the folder `find` located; a `*` path segment stands for
    /// the one folder there (the newest, when there are several).
    pub path: String,
    /// Which files in that folder are this game's.
    #[serde(default)]
    pub matching: SaveMatching,
    /// Only for these consoles (RomM slugs); every console it plays when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub systems: Vec<String>,
    /// Entries whose save folders share one layout (an emulator and its libretro core) name
    /// it the same, so their archives match and either one finds the other's saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// The folder is one the player picks in the program itself, found by a file in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub find: Option<SaveFind>,
    /// Android: the app shares its own folder through Android's file picker (its document
    /// provider, e.g. `{package}.user`). `path` starts with `{provider}`, that folder; the
    /// player allows Romora to see it once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// What the `*` segments of `path` are called before the program has made them, in order,
    /// for programs that always use the same names: the save is there at the first start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub first: Vec<String>,
    /// The `profiles.dat` of a Switch emulator of the yuzu family, whose user names the `*`
    /// folder of `path`. Romora makes it when the emulator has none yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users: Option<String>,
}

/// How a port's save looks inside its save folder, for ports that keep it below a folder their
/// setup profile doesn't name (Longshot's fixed user id). Only for those: elsewhere the declared
/// folders are enough.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveShape {
    /// Files that prove a folder holds the save (`slot_*/progress.sav`).
    pub files: Vec<String>,
    /// The folder they belong in, starting with the name of the port's save folder.
    pub folder: String,
    /// Programs that keep the very same files, by their save `layout`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub same_as: Vec<SameSaves>,
}

/// Where programs sharing a save `layout` keep the files of a [`SaveShape`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SameSaves {
    pub layout: String,
    /// The game's folder there (a Switch title id).
    pub folder: String,
}

/// A path inside a save folder: relative, and never out of it.
fn inside(path: &str) -> bool {
    !path.is_empty() && !path.contains(['\\', ':', '{']) && path.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

impl SaveShape {
    pub fn is_valid(&self) -> bool {
        !self.files.is_empty() && self.files.iter().all(|f| inside(f)) && inside(&self.folder) && self.same_as.iter().all(|s| inside(&s.folder) && !s.layout.is_empty())
    }
}

/// A save folder the player chooses inside the program (its storage or user folder), which
/// Romora finds afterwards by a file only that folder has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFind {
    /// A file or folder, relative to the picked folder, that proves it is the one.
    pub marker: String,
    /// The folder Romora suggests (and creates, so it can be picked).
    pub pick: String,
    /// Where to look for it, two folders deep; the suggested folder's parent when empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
}

impl SaveFind {
    /// The suggested folder as the player sees it: "Storage/PSP".
    pub fn pick_label(&self) -> String {
        self.pick.replace("{shared}", "{storage}/Romora").replace("{storage}", "Storage")
    }
}

impl SaveLocation {
    /// Whether it applies to games of `system`.
    pub fn covers(&self, system: &str) -> bool {
        self.systems.is_empty() || self.systems.iter().any(|s| crate::platforms::same(s, system))
    }

    /// Android: whether Romora can reach it: in shared storage, through the app's shared folder,
    /// or in the app's own folders when Romora installs apps with its save bridge.
    pub fn reachable_on_android(&self) -> bool {
        self.in_shared_storage()
            || (self.provider.is_some() && self.path.starts_with("{provider}"))
            || (self.in_app_files() && crate::platform::patched::is_active())
    }

    /// Android: whether it lies in the app's own folders (`{app_files}`, `{app_data}`), which
    /// Romora reads only for apps it installed with its save bridge (platform/patched.rs).
    pub fn in_app_files(&self) -> bool {
        self.path.starts_with("{app_files}") || self.path.starts_with("{app_data}")
    }

    /// Android: whether it lies in shared storage (Romora's folder or the storage root), which
    /// Romora reads with "All files access".
    pub fn in_shared_storage(&self) -> bool {
        let shared = |p: &str| p.contains("{shared}") || p.contains("{storage}");
        shared(&self.path) || self.find.as_ref().is_some_and(|f| shared(&f.pick) && f.search.as_deref().is_none_or(shared))
    }
}

/// How the files of one game are told apart in an emulator's save folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SaveMatching {
    /// `<ROM name>.<save extension>`.
    #[default]
    Rom,
    /// Files the emulator wrote while the game ran, for emulators that name saves after
    /// something else (the game's internal title, a hash). The game's synced files are put
    /// in the folder before it starts.
    Changed,
    /// The whole folder, sub-folders included, is this game's (a port's own save folder).
    /// It syncs as one archive (`launcher::tree_saves`).
    Tree,
    /// Each sub-folder is one game's saves (PSP `SAVEDATA`, 3DS and Wii title folders). The
    /// game's are those it wrote while it ran plus those it had before; they sync as one
    /// archive per game.
    #[serde(rename = "game_folders")]
    GameFolders,
}
