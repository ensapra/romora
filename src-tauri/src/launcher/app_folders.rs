//! Android: save folders inside another app's own storage that the app shares through
//! Android's file picker (its document provider, as Dolphin does). The player allows Romora to
//! see that folder once; from then on Romora keeps a private copy of the save part of it in
//! step: pulled before the game's saves are put in place and after the game, pushed back after
//! they are put in place. The save bridge works on that copy like on any folder. Nothing is
//! deleted in the app's folder, except the exact files of a playthrough the game left, once
//! they are in the backups (`left_saves`).

use std::path::{Path, PathBuf};

use tauri::AppHandle;

use crate::android_storage::{self, Mirror};
use crate::catalog::{Manifest, SaveLocation};

/// One app's shared folder, as Romora reaches it for a game.
pub struct AppFolder {
    /// The folder grant the player gave.
    tree: String,
    /// The part of the folder Romora copies: the location's path below `{provider}`, up to its
    /// first `*` segment.
    subpath: String,
    /// Romora's private copy of the app's folder, for `{provider}`.
    pub copy: PathBuf,
}

/// The app's provider for `loc`, with `{package}` filled in, and the part of it to copy.
fn target(loc: &SaveLocation, package: &str) -> Option<(String, String)> {
    let authority = loc.provider.as_ref()?.replace("{package}", package);
    let rest = loc.path.strip_prefix("{provider}")?;
    let subpath: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).take_while(|p| !p.contains('*') && !p.contains('{')).collect();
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

fn open_tree(app: &AppHandle, loc: &SaveLocation, package: &str, tree: String, scope: Option<&str>) -> Result<AppFolder, String> {
    let (authority, subpath) = target(loc, package).ok_or("Invalid save provider path")?;
    let mut copy = android_storage::managed_root_now(app)?
        .parent()
        .map(Path::to_path_buf)
        .ok_or("Romora's private storage is unavailable")?
        .join("app-folders")
        .join(&authority);
    if let Some(scope) = scope { copy = copy.join(crate::library::sanitize(scope)); }
    let folder = AppFolder { tree, subpath, copy };
    folder.sync(app, Mirror::Pull)?;
    Ok(folder)
}

/// Translate existing private save rules for the generic bridge. Shared rules (RetroArch)
/// continue to use normal shared storage, including the player's existing permissions.
fn patched_location(locations: &[SaveLocation], platform: &str, system: &str) -> Option<SaveLocation> {
    let private: Vec<_> = locations.iter().filter(|l| l.in_app_files()).cloned().collect();
    let mut loc = super::bridge::location(&private, platform, system)?.clone();
    loc.path = loc.path.replacen("{app_files}", "{provider}/files", 1).replacen("{app_data}", "{provider}/data", 1);
    loc.provider = Some("{package}.romora.saves".into());
    Some(loc)
}

pub fn patched(app: &AppHandle, locations: &[SaveLocation], platform: &str, system: &str, package: &str, game_id: &str) -> Result<Option<(SaveLocation, AppFolder)>, String> {
    if platform != "android" || crate::platform::container::has(app, package) { return Ok(None); }
    let Some(tree) = crate::platform::patched::tree(app, package)? else { return Ok(None); };
    let Some(loc) = patched_location(locations, platform, system) else { return Ok(None); };
    let folder = open_tree(app, &loc, package, tree, Some(game_id))?;
    Ok(Some((loc, folder)))
}

impl AppFolder {
    fn sync(&self, app: &AppHandle, way: Mirror) -> Result<usize, String> {
        let local = self.copy.join(&self.subpath);
        std::fs::create_dir_all(&local).map_err(|e| format!("Could not create {}: {e}", local.display()))?;
        android_storage::mirror_provider(app, &self.tree, &self.subpath, &local, way)
    }

    /// Writes saves put in Romora's copy back into the app's folder, after deleting there what
    /// was `removed` from the copy on purpose.
    pub fn push(&self, app: &AppHandle, removed: &[PathBuf]) -> Result<(), String> {
        self.sync(app, Mirror::Push { remove: gone(&self.copy.join(&self.subpath), removed) }).map(drop)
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
            let loc = patched_location(&m.saves, "android", system).unwrap_or_else(|| panic!("{id}: no private save route"));
            let (authority, subpath) = target(&loc, "test.app").expect(id);
            assert_eq!(authority, "test.app.romora.saves", "{id}");
            assert!(subpath == "files" || subpath.starts_with("files/") || subpath.starts_with("data/"), "{id}: {subpath}");
            assert!(!loc.path.contains("{app_files}") && !loc.path.contains("{app_data}"), "{id}");
        }
        let retroarch = entries.iter().find(|m| m.id == "retroarch").unwrap();
        assert!(retroarch.saves.iter().any(|s| s.platform == "android" && s.path.starts_with("{shared}/retroarch/saves")));
    }

    #[test]
    fn patch_rules_keep_layout_and_matching_and_choose_console_overrides() {
        let generic = SaveLocation { platform: "android".into(), path: "{app_files}/saves".into(), ..Default::default() };
        let specific = SaveLocation { systems: vec!["psp".into()], path: "{app_data}/files/cards/*".into(), ..generic.clone() };
        let rules = [generic.clone(), specific];
        assert_eq!(patched_location(&rules, "android", "psp").unwrap().path, "{provider}/data/files/cards/*");
        assert_eq!(patched_location(&rules, "android", "gba").unwrap().path, "{provider}/files/saves");
        assert!(patched_location(&[generic], "linux", "gba").is_none());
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
        let bad = SaveLocation { path: "{provider}/../x".into(), ..loc.clone() };
        assert_eq!(target(&bad, "a.b"), None);
        assert_eq!(target(&SaveLocation { provider: None, ..loc }, "a.b"), None);
    }
}
