//! The folders a program uses, by placeholder name, and where its config file is.

use std::path::{Path, PathBuf};

#[cfg(not(target_os = "android"))]
use super::values::{self, Values};

/// Folder under the emulators folder holding Linux and macOS emulators' own config and data, kept
/// apart from the install so updates do not wipe the player's settings.
/// Where older Romora kept emulators' own config and data folders: `<emulators>/.profiles/<id>/`.
#[cfg(not(target_os = "android"))]
const PROFILES_DIR: &str = ".profiles";

/// The value naming that old folder, only for bringing its data in.
#[cfg(not(target_os = "android"))]
pub(super) const LEGACY_PROFILE: &str = "legacy_profile";

/// The folder placeholders of an installed program, game or not: everything a config path
/// may use.
#[cfg(not(target_os = "android"))]
pub fn folder_values(id: &str, program: &Path, install: &Path, emulators: &Path) -> Values {
    let mut v = Values::default();
    // The program's own folders live inside its install, like everything else it keeps.
    // Older Romora kept them in `<emulators>/.profiles/<id>/`: brought in once (`configure`).
    v.set("install", install)
        .set("program_dir", program.parent().unwrap_or(install))
        .set(LEGACY_PROFILE, &emulators.join(PROFILES_DIR).join(id));
    for (name, dir) in own_folders(install) {
        v.set(name, &dir);
    }
    // The player's own folders. Left unset where the system has none, so a path using
    // one fails to fill and that config is skipped.
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    for (name, var) in [("home", home), ("app_data", "APPDATA"), ("local_app_data", "LOCALAPPDATA")] {
        if let Some(dir) = std::env::var_os(var).filter(|d| !d.is_empty()) {
            v.set(name, Path::new(&dir));
        }
    }
    v
}

/// The program's own config, data, cache and (macOS) home folders inside its install, by
/// placeholder name.
pub fn own_folders(install: &Path) -> [(&'static str, PathBuf); 4] {
    [
        ("config_home", install.join("config")),
        ("data_home", install.join("data")),
        ("cache_home", install.join("cache")),
        ("profile_home", install.join("home")),
    ]
}

/// Where a config path template points for this program. None when it is in one of the
/// player's own folders and this system has none, or the program runs in portable mode
/// (`portable.txt` beside it) and so reads its own folder instead.
#[cfg(not(target_os = "android"))]
pub fn config_path(template: &str, values: &Values, program: &Path, install: &Path) -> Result<Option<PathBuf>, String> {
    let in_user_dir = values::names(template).iter().any(|n| values::USER_DIRS.contains(n));
    if in_user_dir && program.parent().unwrap_or(install).join("portable.txt").is_file() {
        return Ok(None);
    }
    match values.fill(template) {
        Err(_) if in_user_dir => Ok(None),
        filled => Ok(Some(PathBuf::from(filled?))),
    }
}
