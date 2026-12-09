//! Android: save folders inside another app's own storage that the app shares through
//! Android's file picker (its document provider, as Dolphin does). The player allows Romora to
//! see that folder once; from then on Romora keeps a private copy of the save part of it in
//! step: pulled before the game's saves are put in place and after the game, pushed back after
//! they are put in place. The save bridge works on that copy like on any folder. Nothing is
//! ever deleted in the app's folder.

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
    let Some((authority, subpath)) = target(loc, package) else { return Ok(None) };
    let tree = match android_storage::provider_access(app, &authority)? {
        Some(tree) => tree,
        None if ask => match android_storage::pick_provider(app, &authority)? {
            Some(tree) => tree,
            None => return Ok(None),
        },
        None => return Ok(None),
    };
    let copy = android_storage::managed_root_now(app)?
        .parent()
        .map(Path::to_path_buf)
        .ok_or("Romora's private storage is unavailable")?
        .join("app-folders")
        .join(&authority);
    let folder = AppFolder { tree, subpath, copy };
    folder.sync(app, Mirror::Pull)?;
    Ok(Some(folder))
}

impl AppFolder {
    fn sync(&self, app: &AppHandle, way: Mirror) -> Result<usize, String> {
        let local = self.copy.join(&self.subpath);
        std::fs::create_dir_all(&local).map_err(|e| format!("Could not create {}: {e}", local.display()))?;
        android_storage::mirror_provider(app, &self.tree, &self.subpath, &local, way)
    }

    /// Writes saves put in Romora's copy back into the app's folder.
    pub fn push(&self, app: &AppHandle) -> Result<usize, String> {
        self.sync(app, Mirror::Push)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
