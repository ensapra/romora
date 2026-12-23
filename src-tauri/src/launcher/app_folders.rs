//! Android: save folders inside another app's own storage, which Romora reaches through a
//! document provider: the app's own (Dolphin shares its folder through Android's file picker,
//! and the player allows Romora to see it once), or the save bridge Romora adds to apps it
//! installs (platform/patched.rs), for `{app_files}` and `{app_data}`. Romora keeps a private
//! copy of the save part of the folder in step: pulled before the game's saves are put in place
//! and after the game, pushed back after they are put in place. The save bridge works on that
//! copy like on any folder. Nothing is deleted in the app's folder, except the exact files of a
//! playthrough the game left, once they are in the backups (`left_saves`).

use std::path::{Path, PathBuf};

use tauri::AppHandle;

use crate::android_storage::{self, Mirror};
use crate::catalog::{Manifest, SaveLocation};

use super::bridge::{self, AppFolders, Put};

/// One app's shared folder, as Romora reaches it for a game.
pub struct AppFolder {
    /// The folder grant the player gave, or the save bridge's own tree.
    tree: String,
    /// The part of the folder Romora copies: the location's path in it, up to its first `*`
    /// segment.
    subpath: String,
    /// Romora's private copy of the app's folder, for `{provider}`.
    pub copy: PathBuf,
    /// The save bridge's tree: pulling makes the copy exactly what the app has.
    bridged: bool,
}

/// The save bridge's provider and its folders for `{app_files}` and `{app_data}`
/// (android-patch/provider/SaveProvider.java).
const BRIDGE: &str = "{package}.romora.saves";
const OWN: [(&str, &str); 2] = [("{app_files}", "files"), ("{app_data}", "data")];

/// The provider that reaches `loc`, with `{package}` filled in, and the part of it to copy.
fn target(loc: &SaveLocation, package: &str) -> Option<(String, String)> {
    let own = OWN.iter().find_map(|(name, folder)| Some((BRIDGE, format!("{folder}{}", loc.path.strip_prefix(name)?))));
    let (authority, path) = match own {
        Some(own) => own,
        None => (loc.provider.as_deref()?, loc.path.strip_prefix("{provider}")?.to_string()),
    };
    let authority = authority.replace("{package}", package);
    let subpath: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).take_while(|p| !p.contains(['*', '{', '|'])).collect();
    let safe = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    (safe(&authority) && subpath.iter().all(|p| *p != "." && *p != "..")).then(|| (authority, subpath.join("/")))
}

/// The Android app id an entry is installed as: the one read from Romora's download, else the
/// one its entry gives.
pub fn package(app: &AppHandle, m: &Manifest, platform: &str) -> Option<String> {
    crate::apps::android_package(app, &m.id).or_else(|| m.build_for(platform)?.android.as_ref().map(|a| a.package.clone())).filter(|p| !p.is_empty())
}

/// Opens the app's shared folder for `loc` and pulls its save part into Romora's copy. Without
/// a grant yet, `ask` opens the system picker at that folder. None when the player hasn't
/// allowed it (or the app doesn't share it).
pub fn open(app: &AppHandle, loc: &SaveLocation, package: &str, ask: bool) -> Result<Option<AppFolder>, String> {
    let Some((authority, _)) = target(loc, package) else { return Ok(None) };
    let tree = match android_storage::provider_access(app, &authority)? {
        Some(tree) => tree,
        None if ask => match android_storage::pick_provider(app, &authority)? {
            Some(tree) => tree,
            None => return Ok(None),
        },
        None => return Ok(None),
    };
    open_tree(app, loc, package, tree, None).map(Some)
}

/// The part of a patched app's own folders that holds this game's saves, pulled into a copy
/// made for this game. None for an app without the save bridge, and for an entry whose saves
/// aren't in the app's own folders (RetroArch's stay in shared storage).
pub fn open_patched(app: &AppHandle, locations: &[SaveLocation], platform: &str, system: &str, package: &str, game_id: &str) -> Result<Option<AppFolder>, String> {
    let Some(loc) = bridge::pick(locations, platform, system, true) else { return Ok(None) };
    let Some(tree) = crate::platform::patched::tree(app, package)? else { return Ok(None) };
    open_tree(app, loc, package, tree, Some(game_id)).map(Some)
}

fn open_tree(app: &AppHandle, loc: &SaveLocation, package: &str, tree: String, game_id: Option<&str>) -> Result<AppFolder, String> {
    let (authority, subpath) = target(loc, package).ok_or("Invalid save provider path")?;
    let mut copy = android_storage::managed_root_now(app)?
        .parent()
        .map(Path::to_path_buf)
        .ok_or("Romora's private storage is unavailable")?
        .join("app-folders")
        .join(&authority);
    if let Some(id) = game_id {
        copy = copy.join(crate::library::sanitize(id));
    }
    let folder = AppFolder { tree, subpath, copy, bridged: loc.in_app_files() };
    folder.sync(app, Mirror::Pull)?;
    Ok(folder)
}

impl AppFolder {
    fn sync(&self, app: &AppHandle, way: Mirror) -> Result<usize, String> {
        let local = self.copy.join(&self.subpath);
        std::fs::create_dir_all(&local).map_err(|e| format!("Could not create {}: {e}", local.display()))?;
        android_storage::mirror_provider(app, &self.tree, &self.subpath, &local, way)
    }

    /// The app's own folders, as the save bridge gives them.
    pub fn own(&self) -> AppFolders {
        let [files, data] = OWN.map(|(_, folder)| self.copy.join(folder));
        AppFolders { files, data }
    }

    /// Carries what was `put` in Romora's copy into the app's folder, after deleting there what
    /// was removed from the copy on purpose. A copy that is exactly what the app has needs
    /// nothing when nothing changed.
    pub fn push(&self, app: &AppHandle, put: &Put) -> Result<(), String> {
        if self.bridged && put.written == 0 && put.removed.is_empty() {
            return Ok(());
        }
        self.sync(app, Mirror::Push { remove: gone(&self.copy.join(&self.subpath), &put.removed) }).map(drop)
    }
}

/// The paths below `local` of what was removed there and not put back since, in that order.
fn gone(local: &Path, removed: &[PathBuf]) -> Vec<String> {
    removed.iter().filter(|p| !p.exists()).filter_map(|p| Some(p.strip_prefix(local).ok()?.to_string_lossy().replace('\\', "/"))).filter(|p| !p.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_required_android_app_has_a_patch_or_shared_save_route() {
        let entries: Vec<Manifest> = serde_json::from_str(include_str!("../../../addons/romora/entries.json")).unwrap();
        for id in ["dusklight", "zeldawwhdrecomp", "eden", "peanuts-native", "banana-native", "armsx2", "armsx3", "cemu", "ppsspp", "dolphin", "vita3k", "melonds", "skyemu"] {
            let m = entries.iter().find(|m| m.id == id && m.saves.iter().any(SaveLocation::in_app_files)).expect(id);
            let system = m.saves.iter().find(|s| s.platform == "android" && s.in_app_files()).and_then(|s| s.systems.first()).map(String::as_str).unwrap_or("");
            let loc = bridge::pick(&m.saves, "android", system, true).unwrap_or_else(|| panic!("{id}: no private save route"));
            let (authority, subpath) = target(loc, "test.app").expect(id);
            assert_eq!(authority, "test.app.romora.saves", "{id}");
            assert!(subpath == "files" || subpath.starts_with("files/") || subpath.starts_with("data/"), "{id}: {subpath}");
        }
        let retroarch = entries.iter().find(|m| m.id == "retroarch").unwrap();
        assert!(retroarch.saves.iter().any(|s| s.platform == "android" && s.path.starts_with("{shared}/retroarch/saves")));
    }

    #[test]
    fn only_what_is_gone_from_the_copy_is_deleted_in_the_app() {
        let copy = std::env::temp_dir().join(format!("romora-gone-{}", std::process::id()));
        std::fs::create_dir_all(copy.join("saves/A")).unwrap();
        std::fs::write(copy.join("saves/A/back"), b"the new playthrough's").unwrap();
        let removed = ["saves/A/old", "saves/A/back", "saves/B/x", "saves/B", "saves", "elsewhere"].map(|p| copy.join(p));
        assert_eq!(gone(&copy.join("saves"), &removed), ["A/old", "B/x", "B"]);
        std::fs::remove_dir_all(copy).ok();
    }

    #[test]
    fn copies_only_the_save_part_of_the_app_folder() {
        let loc = SaveLocation {
            platform: "android".into(),
            path: "{provider}/Wii/title/00010000".into(),
            provider: Some("{package}.user".into()),
            ..Default::default()
        };
        assert_eq!(target(&loc, "org.dolphinemu.dolphinemu"), Some(("org.dolphinemu.dolphinemu.user".into(), "Wii/title/00010000".into())));
        let wild = SaveLocation { path: "{provider}/nand/user/save/*/x".into(), ..loc.clone() };
        assert_eq!(target(&wild, "a.b").unwrap().1, "nand/user/save");
        let own = SaveLocation { provider: None, path: "{app_data}/files/{disc_region}/Card A".into(), ..loc.clone() };
        assert_eq!(target(&own, "a.b"), Some(("a.b.romora.saves".into(), "data/files".into())));
        let bad = SaveLocation { path: "{provider}/../x".into(), ..loc.clone() };
        assert_eq!(target(&bad, "a.b"), None);
        assert_eq!(target(&SaveLocation { provider: None, ..loc }, "a.b"), None);
    }
}
