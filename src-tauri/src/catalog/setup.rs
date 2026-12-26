//! How a program is set up before it starts: its config file, BIOS files and RetroAchievements.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::settings::PerWindowMode;

use super::lookup;

/// The format of an emulator's config file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigFormat {
    Ini,
    Toml,
    Json,
}

/// How Romora sets an emulator up before a game, so it runs without fiddling: BIOS folder,
/// save folder, controller, fullscreen. See `docs/addon-entries.md`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setup {
    /// Format of the config file. Needed when `config` lists any file.
    #[serde(default)]
    pub format: Option<ConfigFormat>,
    /// Config file per platform id. Platforms left out get no config written.
    #[serde(default)]
    pub config: BTreeMap<String, String>,
    /// Created next to the program to turn on portable mode, so everything it keeps stays in
    /// Romora's install: on Windows, and for ports on Linux too. A name ending in `/` is
    /// a folder, any other an empty file.
    #[serde(default)]
    pub portable: Vec<String>,
    /// Environment variables per platform that tell the program where to keep its data
    /// (`SHIP_HOME = {program_dir}`). Each value is a folder inside the install, which Romora
    /// creates before the game.
    #[serde(default)]
    pub env: BTreeMap<String, BTreeMap<String, String>>,
    /// Where the program kept its data before it ran portable, per platform: copied once into
    /// its portable place (`to`), never replacing a file there and leaving the original alone.
    #[serde(default)]
    pub adopt: BTreeMap<String, Vec<Adopt>>,
    /// Linux: always start the program with its own config, data and cache folders inside
    /// the install (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME` = `{config_home}`,
    /// `{data_home}`, `{cache_home}`), even when no config path or BIOS place uses them.
    #[serde(default)]
    pub profile: bool,
    /// Written before every game: folders Romora owns.
    #[serde(default)]
    pub always: toml::Table,
    /// Written only when missing, so the player's own changes stay.
    #[serde(default)]
    pub defaults: toml::Table,
    /// Only edit the config file once the program has made it, never create it: for
    /// programs that treat a file without their own version keys as an old one to migrate.
    #[serde(default)]
    pub only_existing: bool,
    /// Written before every game for the player's window mode (`[setup.window.fullscreen]`,
    /// `borderless`, `windowed`), like `always`. Borderless uses fullscreen's when left out.
    #[serde(default)]
    pub window: PerWindowMode<toml::Table>,
    /// RetroAchievements sign-in, written while the player is signed in.
    #[serde(default)]
    pub achievements: Option<AchievementsSetup>,
    /// Settings that are the same on every device (graphics options, enhancements, button
    /// bindings), synced between the player's devices through their GitHub settings sync.
    #[serde(default)]
    pub sync: Vec<SyncFile>,
}

impl Setup {
    /// The config file template for a platform id, if this setup writes one there.
    pub fn config_for(&self, platform: &str) -> Option<&str> {
        lookup(&self.config, platform).map(String::as_str)
    }

    /// The environment variables for a platform id (folder templates).
    #[cfg(not(target_os = "android"))]
    pub fn env_for(&self, platform: &str) -> Option<&BTreeMap<String, String>> {
        lookup(&self.env, platform)
    }

    /// Whether this setup puts anything beside the program itself on a platform id.
    #[cfg(not(target_os = "android"))]
    pub fn needs_program_dir(&self, platform: &str) -> bool {
        let env = self.env_for(platform).into_iter().flat_map(BTreeMap::values);
        let adopted = self.adopt_for(platform).iter().map(|a| &a.to);
        !self.portable.is_empty() || env.chain(adopted).chain(lookup(&self.config, platform)).any(|path| path.contains("{program_dir}"))
    }

    /// The old data folders to bring into the install on a platform id.
    #[cfg(not(target_os = "android"))]
    pub fn adopt_for(&self, platform: &str) -> &[Adopt] {
        lookup(&self.adopt, platform).map(Vec::as_slice).unwrap_or_default()
    }
}

/// Data a program kept in one of the player's own folders (`from`, such as
/// `{local_app_data}/Zelda64Recompiled`), or in a folder of an earlier release in the install
/// (`{install}/Game-*/data/save`), brought into its portable place inside the install (`to`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Adopt {
    /// `*` in a folder name stands for any text; of several folders, the last one played wins.
    pub from: String,
    pub to: String,
    /// Only while `to` has no files yet, so the save folders of two installs never mix.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub if_empty: bool,
}

/// One config file whose portable settings sync between the player's devices.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncFile {
    /// Format of the file. Left out: the setup's own `format`.
    #[serde(default)]
    pub format: Option<ConfigFormat>,
    /// The file per platform id. Left out: the setup's own `config`.
    #[serde(default)]
    pub config: BTreeMap<String, String>,
    /// Section (INI) or table path (TOML, JSON, parts joined with `.`; `""` for the top) to
    /// the keys that sync there. A key may use `*` for any run of characters; in TOML and JSON
    /// a matching table syncs every value inside it.
    pub keys: BTreeMap<String, Vec<String>>,
}

impl SyncFile {
    /// The file's format and path template on a platform, falling back to the setup's own.
    pub fn file_for<'a>(&'a self, setup: &'a Setup, platform: &str) -> Option<(ConfigFormat, &'a str)> {
        let path = if self.config.is_empty() { setup.config_for(platform) } else { lookup(&self.config, platform).map(String::as_str) }?;
        Some((self.format.or(setup.format)?, path))
    }
}

/// How an emulator learns the player's RetroAchievements sign-in. Values may use the
/// `{ra.*}` placeholders on top of the usual ones.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AchievementsSetup {
    /// Written before every game while signed in, like `[setup.always]`.
    #[serde(default)]
    pub values: toml::Table,
    /// A file holding only the login token, for emulators that keep it outside their config
    /// (PPSSPP).
    #[serde(default)]
    pub token_file: Option<String>,
}

/// A BIOS or firmware file an emulator needs for a console.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bios {
    /// RomM platform slug of the console.
    pub system: String,
    /// What to call it when it is missing, e.g. "a PlayStation BIOS".
    pub name: String,
    /// Lets setup values point at the file with `{bios.<id>}`.
    #[serde(default)]
    pub id: Option<String>,
    /// File name patterns (`*` = anything, case ignored). Any one match is enough.
    pub files: Vec<String>,
    /// Games start without it.
    #[serde(default)]
    pub optional: bool,
    /// Shown instead of the patterns, e.g. "scph5501.bin for US games".
    #[serde(default)]
    pub hint: Option<String>,
    /// Where the emulator wants the file, per platform id (`*` for all), when it cannot be
    /// pointed at the BIOS folder. Romora copies the file there before each game. A path
    /// ending in `/` keeps the file's own name. A path in the player's own folders (`{home}`,
    /// `{app_data}`, `{local_app_data}`) never replaces a file already there.
    #[serde(default)]
    pub place: BTreeMap<String, String>,
    /// Known good dumps for the console, from a firmware list such as retrobios' (filled in
    /// when the Addons are merged). A file with one of these names counts, and among several
    /// candidates one whose checksum matches is picked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known: Vec<KnownFile>,
    /// Only a file matching one of `known` by checksum counts, e.g. one of several region
    /// BIOS files that share a name in the emulator's folder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub verified: bool,
}

/// One known BIOS or firmware dump.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownFile {
    pub name: String,
    #[serde(default)]
    pub size: u64,
    /// Lowercase hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub md5: Option<String>,
}

impl Bios {
    /// Where this file goes on a platform, if anywhere.
    #[cfg(not(target_os = "android"))]
    pub fn place_for(&self, platform: &str) -> Option<&str> {
        lookup(&self.place, platform).or_else(|| self.place.get("*")).map(String::as_str)
    }
}
