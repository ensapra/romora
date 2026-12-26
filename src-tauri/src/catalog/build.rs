//! What a source gives for each platform: its downloads, programs and launch arguments.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::settings::PerWindowMode;

/// How a port was made. Only shown to the player; every method installs and launches alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    /// Static recompilation of the original machine code (N64Recomp, XenonRecomp, …).
    Recomp,
    /// Rebuilt from a decompilation of the game's source.
    Decomp,
    /// The game's own code running on a runtime written for it.
    Runtime,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Build {
    pub platform: String,
    /// Regular expression matched against the release's file names.
    #[serde(default)]
    pub asset: String,
    /// A file-name glob instead (`Game-*-Windows.zip`), as most catalogs give them.
    #[serde(default)]
    pub glob: Option<String>,
    /// A download outside the release's files, for projects that publish their builds on their
    /// own server: `{version}` is the latest release's tag without a leading `v`. Used instead
    /// of `asset`.
    #[serde(default)]
    pub url: Option<String>,
    /// Another repository on the same forge that publishes this platform's builds, e.g.
    /// RPCS3's per-platform binary repositories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// File to run, inside the download (`*` allowed). Found automatically when left out.
    #[serde(default)]
    pub executable: Option<String>,
    /// Launch arguments. `{rom}` is the ROM's path and `{saves}` the game's save folder.
    /// Emulators get `["{rom}"]` when left out; recomps get none.
    #[serde(default)]
    pub args: Option<Vec<String>>,
    /// Desktop: arguments put before `args` for the player's window mode (`[builds.window]`
    /// with `fullscreen`, `borderless`, `windowed`). Borderless uses fullscreen's when left
    /// out; modes left out add nothing.
    #[serde(default)]
    pub window: PerWindowMode<Vec<String>>,
    /// Copy the player's ROM into the install folder before launch (recomps that look for
    /// it next to their executable).
    #[serde(default)]
    pub rom_beside_executable: bool,
    /// The program starts the game as a process of its own and closes: the session lasts until
    /// every program of this install has closed, not only the one Romora started.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub detaches: bool,
    /// Android: the emulator app to hand the game to.
    #[serde(default)]
    pub android: Option<AndroidLaunch>,
    /// Android: the processor types (ABIs, e.g. `arm64-v8a`) its APK runs on. Empty: any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abis: Vec<String>,
    /// Android: the oldest Android version (API level) its APK runs on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_sdk: Option<u32>,
    /// Android: SHA-256 of the certificate its APK is signed with (lowercase hex). A download
    /// signed by anyone else is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer: Option<String>,
    /// The page (an app store, https) the player installs it from themselves, for apps Romora
    /// can't download. Romora opens it, then finds the app once it is installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
}

/// How to start a game in a separate Android app, as an intent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidLaunch {
    /// Application id, e.g. `org.ppsspp.ppsspp`.
    pub package: String,
    /// Activity to open. Android picks the app's handler for the data when left out.
    #[serde(default)]
    pub activity: Option<String>,
    /// Intent action. Default `android.intent.action.VIEW`.
    #[serde(default)]
    pub action: Option<String>,
    /// Intent data. Default `{rom}`; empty for none.
    #[serde(default)]
    pub data: Option<String>,
    /// String extras, with the same `{rom}` and `{saves}` placeholders.
    #[serde(default)]
    pub extras: BTreeMap<String, String>,
    /// The app opens the game by file path (`{rom}`), so Romora puts it in its shared folder
    /// first (needs "All files access").
    #[serde(default)]
    pub rom_path: bool,
    /// The app takes no game from outside: the player picks it once in Android's file picker.
    /// Romora first puts it in its shared folder, unless the picker reaches it where it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rom_pick: bool,
    /// Core (or other per-console value) for `{core}`, by console, for multi-console apps.
    #[serde(default)]
    pub cores: BTreeMap<String, String>,
    /// A `key = "value"` settings file the app is told to use, kept up to date before each game.
    #[serde(default)]
    pub config: Option<AndroidConfig>,
}

/// Settings Romora writes for an Android app before each game (RetroArch's format). Only these
/// keys are set; whatever else the app saved in the file stays.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidConfig {
    /// Where the file goes, under `{shared}` (Romora's shared folder).
    pub file: String,
    pub values: BTreeMap<String, String>,
}
