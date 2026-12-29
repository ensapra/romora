//! `{name}` placeholders in `[setup]` and `[[bios]]` catalog entries, and the folders they
//! stand for when a game starts.

#[cfg(not(target_os = "android"))]
use std::collections::BTreeMap;
#[cfg(not(target_os = "android"))]
use std::path::Path;

/// Placeholders every setup value may use. `{bios.<id>}` is allowed too, for each `[[bios]]`
/// entry with that `id`.
pub const KNOWN: &[&str] = &[
    // The game's own save folder, synced with RomM.
    "saves",
    // The BIOS folder for the game's console.
    "bios",
    "rom",
    "rom_dir",
    // Where the emulator was installed, and the folder of the program Romora starts.
    "install",
    "program_dir",
    // Linux: the emulator's own config, data and cache folders inside its install
    // (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`).
    "config_home",
    "data_home",
    "cache_home",
    // macOS: the emulator's own home folder inside its install, given to it as `HOME`, for
    // emulators that keep their settings under `$HOME/Library/Application Support`.
    "profile_home",
    // The folder holding the emulator's config file. Not usable in the config path itself.
    "config_dir",
    // The player's own folders, for programs that keep their settings there (ports):
    // home (`$HOME`), and on Windows `%APPDATA%` and `%LOCALAPPDATA%`.
    "home",
    "app_data",
    "local_app_data",
    // The installed release of the emulator, e.g. `2.10`, for configs that record it.
    "app_version",
];

/// The player's own folders: only config paths may use them, and a config whose folder this
/// system lacks is skipped rather than failing the game.
pub const USER_DIRS: &[&str] = &["home", "app_data", "local_app_data"];

/// RetroAchievements placeholders, only for `[setup.achievements]` (see `achievements`).
pub const RA: &[&str] = &[
    // The player's RetroAchievements user name.
    "ra.user",
    // Their login token, as emulators keep it after signing in.
    "ra.token",
    // The same token sealed the way DuckStation stores it.
    "ra.token_duckstation",
    // Unix seconds of the sign-in.
    "ra.login_time",
];

/// Names of the placeholders in `text`, e.g. `["bios", "saves"]` for `{bios}/x{saves}`.
pub fn names(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let Some(len) = rest[start..].find('}') else { break };
        out.push(&rest[start + 1..start + len]);
        rest = &rest[start + len + 1..];
    }
    out
}

/// Whether `name` is a placeholder a manifest may use, given its BIOS ids.
pub fn is_known(name: &str, bios_ids: &[&str]) -> bool {
    KNOWN.contains(&name) || name.strip_prefix("bios.").is_some_and(|id| bios_ids.contains(&id))
}

/// What each placeholder stands for at launch.
#[cfg(not(target_os = "android"))]
#[derive(Debug, Clone, Default)]
pub struct Values(BTreeMap<String, String>);

#[cfg(not(target_os = "android"))]
impl Values {
    pub fn set(&mut self, name: &str, path: &Path) -> &mut Self {
        self.set_text(name, &path.to_string_lossy())
    }

    pub fn set_text(&mut self, name: &str, text: &str) -> &mut Self {
        self.0.insert(name.to_string(), text.to_string());
        self
    }

    /// Replaces every placeholder. Unknown ones are an error rather than left in place, so a
    /// typo never ends up as a folder called `{bois}`.
    pub fn fill(&self, text: &str) -> Result<String, String> {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let Some(len) = rest[start..].find('}') else {
                return Err(format!("`{text}` has an unclosed `{{`"));
            };
            let name = &rest[start + 1..start + len];
            let value = self.0.get(name).ok_or_else(|| format!("`{{{name}}}` is not known here"))?;
            out.push_str(value);
            rest = &rest[start + len + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_and_refuses_unknown_names() {
        let mut v = Values::default();
        v.set("saves", Path::new("/s/psx/Crash")).set("bios", Path::new("/b/psx"));
        assert_eq!(v.fill("{bios}/x-{saves}").unwrap(), "/b/psx/x-/s/psx/Crash");
        assert_eq!(v.fill("plain").unwrap(), "plain");
        assert!(v.fill("{bois}").is_err());
        assert!(v.fill("{saves").is_err());
    }

    #[test]
    fn lists_and_checks_names() {
        assert_eq!(names("{bios}/{bios.flash}x{rom}"), ["bios", "bios.flash", "rom"]);
        assert!(is_known("bios.flash", &["flash"]));
        assert!(!is_known("bios.hdd", &["flash"]));
        assert!(!is_known("homes", &[]));
        assert!(is_known("profile_home", &[]));
    }
}
