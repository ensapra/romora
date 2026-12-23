//! Getting a program ready for one game on a computer: portable mode, its config file, BIOS
//! files where it wants them, and the environment it starts with.

use std::path::{Path, PathBuf};

use crate::catalog::{ConfigFormat, Kind, Manifest, Setup};
use crate::settings::WindowMode;

use super::adopt::{adopt, adopt_legacy_profile};
use super::folders::{config_path, folder_values};
use super::values::Values;
use super::{achievements, bios, config, values};

/// Everything about one launch that setup needs.
pub struct Launch<'a> {
    pub manifest: &'a Manifest,
    /// Device platform id, e.g. `windows-x86_64`.
    pub platform: &'a str,
    /// The game's console (RomM platform slug).
    pub system: &'a str,
    /// The program Romora starts, and the folder it was installed in.
    pub program: &'a Path,
    pub install: &'a Path,
    pub rom: &'a Path,
    /// The game's own save folder.
    pub saves: &'a Path,
    /// The player's emulators folder (Linux profiles live there).
    pub emulators: &'a Path,
    /// The BIOS folder for the game's console.
    pub bios_dir: &'a Path,
    /// The player's RetroAchievements sign-in, when they have one.
    pub achievements: Option<&'a achievements::Login>,
    /// How the player wants the game window.
    pub window: WindowMode,
    /// The installed release of the emulator (its tag, without a leading `v`), for config
    /// files that record which version wrote them.
    pub app_version: &'a str,
}

impl Launch<'_> {
    pub(super) fn values(&self) -> Values {
        let mut v = folder_values(&self.manifest.id, self.program, self.install, self.emulators);
        v.set("saves", self.saves)
            .set("bios", self.bios_dir)
            .set("rom", self.rom)
            .set("rom_dir", self.rom.parent().unwrap_or(Path::new("")));
        v.set_text("app_version", self.app_version);
        // Every BIOS with an id, each in its own console's folder: a multi-system emulator
        // may be told where a console's BIOS is while it runs a game for another one.
        for b in &self.manifest.bios {
            if let Some(id) = &b.id {
                let dir = self.bios_dir_for(&b.system);
                let file = bios::find(b, &dir).unwrap_or_else(|| dir.join(&b.files[0]));
                v.set(&format!("bios.{id}"), &file);
            }
        }
        v
    }

    /// The BIOS folder of `system`, beside the game's console's own.
    fn bios_dir_for(&self, system: &str) -> PathBuf {
        if system == self.system {
            return self.bios_dir.to_path_buf();
        }
        self.bios_dir.parent().unwrap_or(self.bios_dir).join(crate::library::sanitize(system))
    }
}

/// Launch arguments with their placeholders filled: everything setup values may use except
/// `{config_dir}`, such as `{bios.<id>}` for emulators told their BIOS on the command line.
pub fn fill_args(l: &Launch, templates: &[String]) -> Result<Vec<String>, String> {
    let values = l.values();
    templates.iter().map(|t| values.fill(t)).collect()
}

/// Environment for the emulator process.
pub type Env = Vec<(String, String)>;

fn uses_profile(template: &str) -> bool {
    ["{config_home}", "{data_home}", "{cache_home}", "{profile_home}"].iter().any(|p| template.contains(p))
}

/// Gets the emulator ready for this game: portable mode, its config file, and BIOS files
/// copied where it wants them. Returns the environment the emulator must start with
/// (Linux: its own config and data folders; macOS: its own home folder).
pub fn configure(l: &Launch) -> Result<Env, String> {
    let mut values = l.values();
    let mut profile = false;

    if let Some(setup) = &l.manifest.setup {
        // Before anything is written there, so the program's old settings come along: first
        // what older Romora kept in `.profiles`, then what the program kept on its own.
        adopt_legacy_profile(&values);
        adopt(setup.adopt_for(l.platform), &values);
        // Ports on Linux too. Never inside a macOS app bundle, which would break its signature.
        if l.platform.starts_with("windows") || (l.manifest.kind == Kind::Port && l.platform.starts_with("linux")) {
            let dir = l.program.parent().unwrap_or(l.install);
            for marker in &setup.portable {
                let result = match marker.strip_suffix('/') {
                    Some(folder) => std::fs::create_dir_all(dir.join(folder)),
                    None if dir.join(marker).exists() => Ok(()),
                    None => std::fs::write(dir.join(marker), b""),
                };
                result.map_err(|e| format!("Could not turn on portable mode: {e}"))?;
            }
        }
        if let (Some(template), Some(format)) = (setup.config_for(l.platform), setup.format) {
            profile |= uses_profile(template);
            std::fs::create_dir_all(l.saves).map_err(|e| format!("Could not create the save folder: {e}"))?;
            std::fs::create_dir_all(l.bios_dir).map_err(|e| format!("Could not create the BIOS folder: {e}"))?;
            // Skipped: a path in one of the player's own folders when this system has none, or
            // when the program runs in portable mode (`portable.txt` beside it) and so reads its
            // own folder instead; and with `only_existing`, a file the program has not made yet.
            let path = config_path(template, &values, l.program, l.install)?.filter(|p| !setup.only_existing || p.is_file());
            if let Some(path) = path {
                values.set("config_dir", path.parent().unwrap_or(Path::new("")));
                let mut extra = match setup.window.get(l.window) {
                    Some(t) => config::entries(t, &values)?,
                    None => Vec::new(),
                };
                let signed_in = match (&setup.achievements, l.achievements) {
                    (Some(ra), Some(login)) => {
                        let portable = template.starts_with("{program_dir}");
                        achievements::add_values(&mut values, login, portable);
                        achievements::entries(ra, &values)
                    }
                    _ => None,
                };
                if let Some((entries, _)) = &signed_in {
                    extra.extend_from_slice(entries);
                }
                match write_settings(setup, format, &path, &values, &extra) {
                    // Only the window setting was at stake (ports): the game still starts.
                    Err(e) if setup.always.is_empty() && setup.defaults.is_empty() && setup.achievements.is_none() => {
                        eprintln!("Window setting not applied: {e}")
                    }
                    other => other?,
                }
                if let Some((_, Some(file))) = &signed_in {
                    achievements::write_token_file(file, l.achievements.map(|a| a.token.as_str()).unwrap_or_default())?;
                }
            }
        }
    }

    for b in bios::for_system(&l.manifest.bios, l.system) {
        let Some(template) = b.place_for(l.platform) else { continue };
        profile |= uses_profile(template);
        let Some(file) = bios::find(b, l.bios_dir) else { continue };
        // In the player's own folders: skipped where this system has none, a file already
        // there is theirs and stays, and a failure never stops the game.
        let in_user_dir = values::names(template).iter().any(|n| values::USER_DIRS.contains(n));
        let filled = match values.fill(template) {
            Err(_) if in_user_dir => continue,
            filled => PathBuf::from(filled?),
        };
        let dest = if template.ends_with('/') { filled.join(file.file_name().unwrap_or_default()) } else { filled };
        if !in_user_dir {
            bios::place(&file, &dest)?;
        } else if !dest.exists() {
            if let Err(e) = bios::place(&file, &dest) {
                log::warn!("BIOS not placed for {}: {e}", l.manifest.name);
            }
        }
    }

    let mut env = Vec::new();
    let linux = l.platform.starts_with("linux");
    profile |= linux && l.manifest.setup.as_ref().is_some_and(|s| s.profile);
    if profile {
        // macOS apps keep settings under `$HOME/Library`; Linux ones follow the XDG folders.
        let vars: &[(&str, &str)] = if l.platform.starts_with("macos") {
            &[("HOME", "profile_home")]
        } else {
            &[("XDG_CONFIG_HOME", "config_home"), ("XDG_DATA_HOME", "data_home"), ("XDG_CACHE_HOME", "cache_home")]
        };
        for &(var, name) in vars {
            let dir = values.fill(&format!("{{{name}}}"))?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {dir}: {e}"))?;
            env.push((var.to_string(), dir));
        }
    }
    // Where the program keeps its data, when it is told by a variable (ports: `SHIP_HOME`).
    for (var, template) in l.manifest.setup.as_ref().and_then(|s| s.env_for(l.platform)).into_iter().flatten() {
        let dir = values.fill(template)?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {dir}: {e}"))?;
        env.push((var.clone(), dir));
    }
    Ok(env)
}

/// Applies a setup's values (and `extra` ones written every time) to the config file at
/// `path`, rewriting it only on change.
fn write_settings(setup: &Setup, format: ConfigFormat, path: &Path, values: &Values, extra: &[config::Entry]) -> Result<(), String> {
    let current = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Could not read {}: {e}", path.display())),
    };
    let mut always = config::entries(&setup.always, values)?;
    always.extend_from_slice(extra);
    let defaults = config::entries(&setup.defaults, values)?;
    let next = config::apply(format, &current, &always, &defaults)
        .map_err(|e| format!("Could not update {}: {e}", path.display()))?;
    if next == current {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("romora-tmp");
    std::fs::write(&tmp, next).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not write {}: {e}", path.display()))
}
