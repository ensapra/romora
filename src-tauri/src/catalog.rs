//! The entries Romora installs and plays: ports and emulators, as Addons list them (see
//! `addons/` and `docs/addons.md`). An Addon's script returns entries in this shape; the
//! Addon host checks each one, gives it its project id and merges entries for the same
//! project from different Addons into one.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::settings::PerWindowMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A game made native for the player's device: a recompilation, a port built from a
    /// decompilation, or a game-specific runtime. Older files say `recomp`.
    #[serde(alias = "recomp")]
    Port,
    Emulator,
}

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

/// RecompHaven's quality tier for a port (https://recomphaven.com), refreshed by port
/// discovery. Ranks ports nobody has voted on yet; votes always count first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    /// Definitive.
    S,
    /// Complete.
    A,
    /// Playable.
    B,
    /// Rough.
    C,
    /// Experimental.
    D,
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
    pub fn env_for(&self, platform: &str) -> Option<&BTreeMap<String, String>> {
        lookup(&self.env, platform)
    }

    /// The old data folders to bring into the install on a platform id.
    pub fn adopt_for(&self, platform: &str) -> &[Adopt] {
        lookup(&self.adopt, platform).map(Vec::as_slice).unwrap_or_default()
    }
}

/// Data a program kept in one of the player's own folders (`from`, such as
/// `{local_app_data}/Zelda64Recompiled`), brought into its portable place inside the install (`to`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Adopt {
    pub from: String,
    pub to: String,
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
    pub fn place_for(&self, platform: &str) -> Option<&str> {
        lookup(&self.place, platform).or_else(|| self.place.get("*")).map(String::as_str)
    }
}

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

    /// Android: whether it lies in shared storage (Romora's folder or the storage root), which
    /// Romora reads with "All files access", rather than in an app's own storage.
    /// Android: whether Romora can reach it, in shared storage or through the app's shared
    /// folder, rather than it being locked in the app's own storage.
    pub fn reachable_on_android(&self) -> bool {
        self.in_shared_storage()
            || (self.provider.is_some() && self.path.starts_with("{provider}"))
            || (self.in_app_files() && (crate::platform::container::is_active() || crate::platform::patched::is_active()))
    }

    /// Android: whether it lies in the app's own folders (`{app_files}`, `{app_data}`), which
    /// Romora reads only for apps in its app container (experimental build).
    pub fn in_app_files(&self) -> bool {
        self.path.starts_with("{app_files}") || self.path.starts_with("{app_data}")
    }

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

/// A game a recomp is built from. The player's ROM of this game is used to set it up.
/// Where a project lives: its repository, which is also its identity across Addons.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Source {
    /// `owner/repo` (GitLab: `group/project`).
    pub repo: String,
    /// Host name of the Forgejo or Gitea server the repository lives on instead of GitHub,
    /// e.g. `git.eden-emu.dev`. Its releases API has the same shape as GitHub's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge: Option<String>,
    /// On GitLab. Romora reads no GitLab releases itself, so such an entry installs only when
    /// its Addon lists the releases.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gitlab: bool,
    /// Earlier `owner/repo` names of a renamed or moved repository, so an install made under
    /// the old name is still found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub renamed_from: Vec<String>,
    /// Releases read from a web page instead of a forge, for projects that publish their
    /// builds on their own site. Such an entry may have no repository: its Android app id is
    /// then its identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Page>,
}

/// A download page and how to find the newest build on it, the way Obtainium reads one.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Page {
    /// https address of the page (HTML, or JSON listing download addresses).
    pub url: String,
    /// Regular expression a download address must match.
    #[serde(default)]
    pub links: String,
    /// Pages to go through first: each pattern picks the link to open next.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub follow: Vec<String>,
    /// Find addresses anywhere in the page's text, not only in links.
    #[serde(default)]
    pub anywhere: bool,
    /// Take the first matching address as the page lists it instead of sorting them.
    #[serde(default)]
    pub no_sort: bool,
    /// Take the lowest address after sorting rather than the highest.
    #[serde(default)]
    pub reverse: bool,
    /// Sort by the address's last part (the file name) only.
    #[serde(default)]
    pub by_file: bool,
    /// Regular expression for the version, matched against the address (or the whole page).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// How the version is put together from the expression's groups, e.g. `$1` (the default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_groups: Option<String>,
    /// Match the version against the whole page instead of the address.
    #[serde(default)]
    pub version_from_page: bool,    /// The User-Agent the site wants, when it answers only some clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
}

impl Source {
    /// The project's identity: host and repository, lower case (GitHub and its kin treat
    /// names case-blind), e.g. `github.com/zelda64recomp/zelda64recomp`.
    pub fn key(&self) -> String {
        key_of(self.host(), &self.repo)
    }

    pub fn host(&self) -> &str {
        match (&self.forge, self.gitlab) {
            (Some(h), _) => h,
            (None, true) => "gitlab.com",
            (None, false) => "github.com",
        }
    }

    /// Identity keys of the names it had before.
    pub fn old_keys(&self) -> impl Iterator<Item = String> + '_ {
        self.renamed_from.iter().map(|r| key_of(self.host(), r))
    }
}

pub fn key_of(host: &str, repo: &str) -> String {
    format!("{}/{}", host.to_ascii_lowercase(), repo.trim_matches('/').trim_end_matches(".git").to_ascii_lowercase())
}

/// A game a port is built from, or one game of a multi-game pack. The player's ROM of this
/// game is used to set it up.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameRef {
    /// In a pack, the game's id in the release (`games[].id` of recomplauncher.json).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// RomM platform slug, e.g. `n64`.
    pub platform: String,
    pub title: String,
    /// The game's other names: regional titles ("Zelda no Densetsu: …") and the like, so the
    /// player's copy is found whatever it is called.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aka: Vec<String>,
    /// Accepted ROM hashes (lowercase hex). Empty means any ROM of this title.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sha1: Vec<String>,
    /// Pack games: arguments added when this game is played.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Picture of this game, https.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// The game's IGDB id, which RomM also matches games to: finds the player's copy whatever
    /// its title says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub igdb: Option<u64>,
}

impl GameRef {
    /// Its title and its other names.
    pub fn titles(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.title.as_str()).chain(self.aka.iter().map(String::as_str))
    }
}

/// Pictures an Addon gives for an entry: https addresses, fetched when shown, never bundled.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Art {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// Pictures of it in use (screenshots), best first, for the info window's slideshow.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screenshots: Vec<String>,
}

impl Art {
    fn urls(&self) -> impl Iterator<Item = &String> {
        [&self.icon, &self.cover, &self.hero, &self.logo].into_iter().flatten().chain(&self.screenshots)
    }
}

/// A rating from the entry's source: `score` 0 to 5 from `count` reviews.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    pub score: f32,
    pub count: u32,
}

/// What Romora can do with an entry on this device, worked out from what its Addon gives
/// and what Romora supports. Shown on the Store page, so an incomplete integration is never
/// presented as complete.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Support {
    /// Romora can download and install it here.
    pub install: bool,
    /// How Play starts it.
    pub launch: Launch,
    /// Romora sets it up (settings files, BIOS, setup inputs) before it starts.
    pub configure: bool,
    /// Romora knows where its saves are, so they sync and back up.
    pub saves: bool,
    /// What is missing, for the player.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Support {
    /// How much Romora does with it, higher first: installs here, then its saves sync (so
    /// progress is never stuck on one device), then Play starts the game, then setup. The
    /// most compatible entries come first wherever options are ranked, on every device.
    pub fn score(&self) -> u8 {
        (self.install as u8) * 8 + (self.saves as u8) * 4 + (self.launch == Launch::Direct) as u8 * 2 + self.configure as u8
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Launch {
    /// Play starts the game itself, with the player's copy handed over.
    Direct,
    /// Play opens the program, whose own menu picks or sets up the game.
    Program,
    /// Romora can't start it.
    #[default]
    No,
}

/// One Addon's listing of a merged project: where it came from and what it offers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRef {
    pub addon: String,
    pub addon_name: String,
    /// The entry's id in that Addon.
    pub source_id: String,
    pub support: Support,
    /// Its page on the source's own site, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// Romora's id for the project, made by the Addon host from its repository (see `id_for`).
    /// What an Addon script returns here is its own id, moved to `source_id`.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The Addon this entry (its builds and releases) comes from.
    #[serde(default)]
    pub addon: String,
    /// Only adds setup (settings, saves, BIOS, launch details) to a project another Addon
    /// lists: it never shows up on its own. Entries of Addons without `catalog` always are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setup_only: bool,
    /// The entry's id in that Addon.
    #[serde(default)]
    pub source_id: String,
    /// Every Addon listing this project, the one in use first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceRef>,
    /// Ports: how the port was made.
    #[serde(default)]
    pub method: Option<Method>,
    /// Ports: what the player supplies, e.g. "Your own US ROM (.z64)". Shown before install.
    #[serde(default)]
    pub requires: Option<String>,
    /// Other names people search for it by, e.g. an older project name or a common abbreviation.
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    /// Ranks options nobody has voted on yet, e.g. `D` for an experimental emulator.
    #[serde(default)]
    pub tier: Option<Tier>,
    #[serde(default)]
    pub homepage: Option<String>,
    /// When the source first listed it (YYYY-MM-DD), for the Store's "New" picks.
    #[serde(default)]
    pub added: Option<String>,
    #[serde(default)]
    pub art: Art,
    #[serde(default)]
    pub license: Option<String>,
    pub source: Source,
    #[serde(default)]
    pub builds: Vec<Build>,
    /// SHA-256 of release files the source checked, by file name. A download with that name
    /// must match.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pins: BTreeMap<String, String>,
    /// The project's setup profile (recomplauncher.json, format 1) as the source keeps it, for
    /// releases that don't carry their own. A release's own file always wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<serde_json::Value>,
    /// Why Romora can't install it, when the source lists something it can't use (built from
    /// source on the player's computer, a setup program, a GitLab project, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsupported: Option<String>,
    /// Steps the player does by hand after installing, from the source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manual_steps: Vec<String>,
    #[serde(default)]
    pub saves: Vec<SaveLocation>,
    /// The consoles it plays have no in-game saves, so there is nothing to sync.
    #[serde(default)]
    pub no_saves: bool,
    /// Emulators: which save file and layout it uses per console, so the player can see
    /// whether their current save carries over.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub save_formats: Vec<SaveFormat>,
    /// Why Romora can't sync its saves (on the platforms where nothing points it at the save
    /// folder), shown to the player, e.g. "it keeps saves as folders per game.".
    #[serde(default)]
    pub saves_note: Option<String>,
    /// Ports: the games this is a port of. More than one for a pack.
    #[serde(default)]
    pub games: Vec<GameRef>,
    /// Emulators: RomM platform slugs this emulator runs.
    #[serde(default)]
    pub systems: Vec<String>,
    /// Emulators: settings Romora writes before a game starts.
    #[serde(default)]
    pub setup: Option<Setup>,
    /// BIOS and firmware files needed per console.
    #[serde(default)]
    pub bios: Vec<Bios>,
    /// When the source last saw a new release, Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<i64>,
    /// How many players use it, by the source's own count, for ranking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub popularity: Option<u64>,
    /// The source's own rating, when it has one: players' reviews, not Romora's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<Rating>,
    /// How much of it its source says was made with AI: `generated` (mostly) or `assisted`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<AiUse>,
    /// Why it is no longer updated, when its source says the project ended or is archived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    /// Players' reports on its source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports: Option<Reports>,
}

/// How much of a project its source says was made with AI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiUse {
    Generated,
    Assisted,
}

/// Players' reports on a source: how many say it doesn't work, how many hit problems.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reports {
    #[serde(default)]
    pub broken: u32,
    #[serde(default)]
    pub issues: u32,
}

impl Manifest {
    /// An entry as an Addon script returned it, checked. Its id becomes `source_id`, and the
    /// project id is made from its repository.
    pub fn from_addon(value: serde_json::Value, addon: &str) -> Result<Self, String> {
        let mut m: Manifest = serde_json::from_value(value).map_err(|e| e.to_string())?;
        m.source_id = std::mem::take(&mut m.id);
        m.addon = addon.to_string();
        m.sources.clear();
        m.id = match m.app_package() {
            Some(p) if m.source.repo.is_empty() => format!("android--{}", clean_id(p)),
            _ => id_for(&m.source),
        };
        // Sources name consoles their own way (`gc`, `x360`); Romora uses RomM's slugs.
        let slug = |p: &mut String| {
            if let Some(c) = crate::platforms::canonical(p) {
                *p = c.to_string();
            }
        };
        m.games.iter_mut().for_each(|g| slug(&mut g.platform));
        m.systems.iter_mut().for_each(slug);
        m.save_formats.iter_mut().flat_map(|f| f.systems.iter_mut()).for_each(slug);
        m.validate()?;
        Ok(m)
    }

    fn validate(&self) -> Result<(), String> {
        let who = if self.source_id.is_empty() { &self.id } else { &self.source_id };
        if self.source_id.is_empty() || self.source_id.len() > 200 {
            return Err(format!("{who}: every entry needs an id"));
        }
        if !id_ok(&self.id) || self.id == "bios" {
            return Err(format!("{who}: no usable repository for its id"));
        }
        if self.name.trim().is_empty() {
            return Err(format!("{who}: name is empty"));
        }
        crate::autosetup::validate(self).map_err(|e| format!("{who}: {e}"))?;
        for f in &self.save_formats {
            let word = |w: &str| !w.is_empty() && w.len() <= 32 && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            if !word(&f.ext) || !word(&f.format) || f.systems.is_empty() {
                return Err(format!("{who}: save_formats need systems, an ext like `sav` and a format like `raw`"));
            }
        }
        let parts: Vec<&str> = self.source.repo.split('/').collect();
        // An app off any forge (a download page, an app store) is known by its Android app id.
        let off_forge = self.source.repo.is_empty() && self.app_package().is_some();
        if !off_forge && (parts.len() < 2 || parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..")) {
            return Err(format!("{who}: source.repo must be `owner/repo` (or empty, for an Android app off any forge)"));
        }
        if let Some(page) = &self.source.page {
            if !page.url.starts_with("https://") {
                return Err(format!("{who}: source.page.url must start with https://"));
            }
            for re in std::iter::once(&page.links).chain(&page.follow).chain(&page.version) {
                regex_lite::Regex::new(re).map_err(|e| format!("{who}: source.page pattern `{re}` is not valid: {e}"))?;
            }
        }
        if let Some(host) = &self.source.forge {
            if !forge_host_ok(host) {
                return Err(format!("{who}: source.forge must be a host name such as `git.example.org`"));
            }
        }
        for url in self.art.urls().chain(self.games.iter().filter_map(|g| g.cover.as_ref())) {
            if !url.starts_with("https://") {
                return Err(format!("{who}: pictures must be https addresses"));
            }
        }
        for b in &self.builds {
            if !known_platform(&b.platform) {
                return Err(format!("{who}: unknown platform `{}`", b.platform));
            }
            if b.repo.as_ref().is_some_and(|r| r.split('/').count() != 2 || r.split('/').any(|p| p.is_empty() || p == "..")) {
                return Err(format!("{who}: repo for {} must be `owner/repo`", b.platform));
            }
            if b.android.is_some() && b.platform != "android" {
                return Err(format!("{who}: android launch belongs to the android build, not {}", b.platform));
            }
            match (&b.url, &b.glob) {
                (Some(url), _) if !url.starts_with("https://") => {
                    return Err(format!("{who}: url for {} must start with https://", b.platform));
                }
                (Some(_), _) if !b.asset.is_empty() || b.glob.is_some() => {
                    return Err(format!("{who}: give one of asset, glob or url for {}", b.platform));
                }
                (Some(_), _) => {}
                (None, Some(_)) if !b.asset.is_empty() => {
                    return Err(format!("{who}: give one of asset, glob or url for {}", b.platform));
                }
                (None, Some(_)) => {}
                (None, None) => {
                    regex_lite::Regex::new(&b.asset)
                        .map_err(|e| format!("{who}: asset pattern for {} is not valid: {e}", b.platform))?;
                }
            }
            if b.store.as_ref().is_some_and(|u| !u.starts_with("https://")) {
                return Err(format!("{who}: store for {} must start with https://", b.platform));
            }
            if let Some(a) = &b.android {
                if let Some(c) = &a.config {
                    if !c.file.starts_with("{shared}/") || c.file.contains("..") {
                        return Err(format!("{who}: android config file must be inside {{shared}}/"));
                    }
                }
            }
        }
        for (name, sha) in &self.pins {
            if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("{who}: pin for {name} is not a SHA-256"));
            }
        }
        match self.kind {
            Kind::Port if self.games.is_empty() => Err(format!("{who}: a port must list at least one game")),
            Kind::Emulator if self.method.is_some() => Err(format!("{who}: `method` is only for ports")),
            _ => Ok(()),
        }
    }

    /// The build for a platform id such as `windows-x86_64` or `android`.
    ///
    /// A Mac also takes a build listed for plain `macos` (universal, or one Rosetta runs).
    pub fn build_for(&self, platform: &str) -> Option<&Build> {
        platform_ids(platform).find_map(|p| self.builds.iter().find(|b| b.platform == p))
    }

    /// The store page the player installs it from on `platform`, when Romora downloads nothing.
    pub fn store_page(&self, platform: &str) -> Option<&str> {
        self.build_for(platform)?.store.as_deref()
    }

    /// The Android app id its Android build names, if it has one.
    pub fn app_package(&self) -> Option<&str> {
        self.builds.iter().find(|b| b.platform == "android")?.android.as_ref().map(|a| a.package.as_str()).filter(|p| !p.is_empty())
    }

    /// The project's identity across Addons: its repository, else (an app published only on
    /// a web page or an app store) its Android app id.
    pub fn key(&self) -> String {
        match self.app_package() {
            Some(p) if self.source.repo.is_empty() => format!("android/{}", p.to_ascii_lowercase()),
            _ => self.source.key(),
        }
    }

    /// The repository that publishes `platform`'s builds: the build's own, else the project's.
    pub fn repo_for(&self, platform: &str) -> &str {
        self.build_for(platform).and_then(|b| b.repo.as_deref()).unwrap_or(&self.source.repo)
    }

    /// What Romora can do with this entry on `platform`. Never more than the entry gives:
    /// an install needs a build here, a direct launch a start program or launch arguments,
    /// configuring a profile or setup, saves a known save location.
    pub fn support(&self, platform: &str) -> Support {
        let mut notes = Vec::new();
        let build = self.build_for(platform);
        let install = match (&self.unsupported, build) {
            (Some(why), _) => {
                notes.push(why.clone());
                false
            }
            (None, None) => {
                notes.push("No build for this device.".into());
                false
            }
            (None, Some(_)) if self.source.gitlab && !self.lists_own_releases() => {
                notes.push("It is on GitLab, whose releases Romora doesn't read yet.".into());
                false
            }
            (None, Some(b)) => match crate::platform::device::android_mismatch(platform, &b.abis, b.min_sdk) {
                Some(why) => {
                    notes.push(why);
                    false
                }
                None => true,
            },
        };
        if build.is_some_and(|b| b.store.is_some()) {
            notes.push("You install it from its store page; Romora finds it once it is installed.".into());
        }
        let profile_start = self.profile.as_ref().is_some_and(|p| p.get("start").is_some());
        let launch = match (self.kind, build) {
            (_, None) => Launch::No,
            (Kind::Emulator, Some(_)) => Launch::Direct,
            (Kind::Port, Some(b)) if profile_start || b.args.as_ref().is_some_and(|a| a.iter().any(|x| x.contains("{rom}"))) || b.android.is_some() => Launch::Direct,
            (Kind::Port, Some(_)) => Launch::Program,
        };
        if launch == Launch::Program && install {
            notes.push("Play opens the program; pick your game in its own menu.".into());
        }
        if !self.manual_steps.is_empty() {
            notes.push("Needs steps by hand after installing.".into());
        }
        if let Some(why) = &self.ended {
            notes.push(format!("No longer updated: {why}"));
        }
        if let Some(r) = self.reports.filter(|r| r.broken > 0) {
            let players = |n: u32| if n == 1 { "1 player reports".to_string() } else { format!("{n} players report") };
            notes.push(format!("{} it doesn't work here.", players(r.broken)));
        }
        if let Some(find) = self.saves.iter().filter(|l| platform_ids(platform).any(|p| p == l.platform)).find_map(|l| l.find.as_ref()) {
            notes.push(format!("Its saves sync once you choose \"{}\" as its folder in the app.", find.pick_label()));
        }
        if self.saves.iter().any(|l| platform_ids(platform).any(|p| p == l.platform) && l.provider.is_some()) {
            notes.push("Its saves sync once you let Romora see its folder (asked the first time you play).".into());
        }
        let configure = self.setup.is_some() || !self.bios.is_empty() || self.profile.as_ref().is_some_and(|p| p.get("inputs").is_some() || p.get("game").is_some() || p.get("settings").is_some());
        let saves = self.no_saves
            || crate::save_support::of(self, platform).synced()
            || self.profile.as_ref().is_some_and(|p| p.get("saves").is_some());
        Support { install, launch, configure, saves, notes }
    }

    /// Whether its Addon lists releases itself (set by the Addon host).
    fn lists_own_releases(&self) -> bool {
        crate::addons::lists_releases(&self.addon)
    }
}

/// Romora's id for a project: `owner--repo` on GitHub, `host--owner--repo` elsewhere, lower
/// case, other characters as `-`. GitHub owners can't hold `--`, so ids don't collide.
pub fn id_for(source: &Source) -> String {
    let path = source.repo.trim_matches('/').trim_end_matches(".git").split('/').map(clean_id).collect::<Vec<_>>().join("--");
    match source.host() {
        "github.com" => path,
        host => format!("{}--{path}", clean_id(host)),
    }
}

fn clean_id(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect()
}

fn id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._".contains(c))
        && !id.starts_with(['.', '-'])
}

/// A bare host name: letters, digits, `-` and dots, with at least one dot.
fn forge_host_ok(host: &str) -> bool {
    host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// Every entry the enabled Addons list, merged by project.
pub fn all() -> std::sync::Arc<Vec<Manifest>> {
    crate::addons::entries()
}

/// The entry with project id `id`, also under an id it had before its repository was renamed.
pub fn find(id: &str) -> Option<Manifest> {
    let all = all();
    all.iter()
        .find(|m| m.id == id)
        .or_else(|| {
            all.iter().find(|m| {
                m.source.renamed_from.iter().any(|old| id_for(&Source { repo: old.clone(), ..m.source.clone() }) == id)
            })
        })
        .cloned()
}

/// Platform id of the running build, as used in builds.
pub fn current_platform() -> &'static str {
    crate::platform::current().catalog_id
}

/// The ids a device's platform answers to, most specific first: a Mac takes
/// `macos-aarch64` (or `macos-x86_64`) builds, then `macos` ones, which are universal.
pub fn platform_ids(platform: &str) -> impl Iterator<Item = &str> {
    let family = platform.strip_prefix("macos-").map(|_| "macos");
    std::iter::once(platform).chain(family)
}

/// The value for a platform id in a per-platform table, following `platform_ids`.
fn lookup<'a, V>(table: &'a BTreeMap<String, V>, platform: &str) -> Option<&'a V> {
    platform_ids(platform).find_map(|p| table.get(p))
}

/// Whether `id` is a platform id entries may use.
pub fn known_platform(id: &str) -> bool {
    const KNOWN: &[&str] = &[
        "windows-x86_64", "linux-x86_64", "linux-aarch64", "android", "macos", "macos-aarch64", "macos-x86_64",
    ];
    KNOWN.contains(&id)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;

    /// An entry as a test Addon would return it.
    pub fn entry(v: serde_json::Value) -> Manifest {
        Manifest::from_addon(v, "test").unwrap()
    }

    /// An entry written in TOML, as the older catalog files were (`[source] github = …`).
    pub fn toml_entry(text: &str) -> Manifest {
        let v: toml::Value = toml::from_str(text).unwrap();
        let mut j = serde_json::to_value(v).unwrap();
        if let Some(repo) = j["source"].as_object_mut().and_then(|s| s.remove("github")) {
            j["source"]["repo"] = repo;
        }
        entry(j)
    }

    /// Every entry of the built-in Romora Addon, as setup data for what any Addon lists.
    pub fn profiles() -> Vec<Manifest> {
        let pkg = crate::addons::package::bundled().into_iter().find(|p| p.manifest.id == "romora").unwrap();
        let (entries, report) = crate::addons::read_catalog(&pkg, Default::default()).unwrap();
        assert_eq!(report.skipped, 0, "{:?}", report.problems);
        entries
    }

    /// The entries the built-in Romora Addon lists itself (emulators no other source has).
    pub fn own_list() -> Vec<Manifest> {
        let pkg = crate::addons::package::bundled().into_iter().find(|p| p.manifest.id == "romora").unwrap();
        crate::addons::read_catalog(&pkg, Default::default()).unwrap().0.into_iter().filter(|e| !e.setup_only).collect()
    }

    /// An entry of the built-in Romora Addon, by its id there (`duckstation`).
    pub fn profile(id: &str) -> Manifest {
        profiles().into_iter().find(|m| m.source_id == id).unwrap_or_else(|| panic!("no profile {id}"))
    }

    fn emu() -> serde_json::Value {
        json!({ "id": "x", "name": "X", "kind": "emulator", "systems": ["psx"], "source": { "repo": "A/b" } })
    }

    #[test]
    fn ids_come_from_the_repository() {
        let m = entry(emu());
        assert_eq!((m.id.as_str(), m.source_id.as_str(), m.addon.as_str()), ("a--b", "x", "test"));
        assert_eq!(m.source.key(), "github.com/a/b");
        let forge = Source { repo: "eden-emu/eden".into(), forge: Some("git.eden-emu.dev".into()), ..Default::default() };
        assert_eq!(id_for(&forge), "git.eden-emu.dev--eden-emu--eden");
        let lab = Source { repo: "g/sub/p".into(), gitlab: true, ..Default::default() };
        assert_eq!(lab.key(), "gitlab.com/g/sub/p");
    }

    #[test]
    fn macs_fall_back_to_universal_builds() {
        let mut v = emu();
        v["builds"] = json!([{ "platform": "macos", "asset": "universal" }, { "platform": "macos-x86_64", "glob": "*intel*" }]);
        let m = entry(v);
        assert_eq!(m.build_for("macos-aarch64").unwrap().asset, "universal");
        assert_eq!(m.build_for("macos-x86_64").unwrap().glob.as_deref(), Some("*intel*"));
        assert!(m.build_for("linux-x86_64").is_none());
    }

    #[test]
    fn refuses_bad_entries() {
        for (k, bad) in [
            ("builds", json!([{ "platform": "mac", "asset": "x" }])),
            ("builds", json!([{ "platform": "linux-x86_64", "asset": "x", "glob": "y" }])),
            ("builds", json!([{ "platform": "macos", "asset": "x", "android": { "package": "a.b" } }])),
            ("source", json!({ "repo": "nope" })),
            ("source", json!({ "repo": "../x" })),
            ("art", json!({ "icon": "http://x/a.png" })),
            ("pins", json!({ "a.zip": "abc" })),
            ("name", json!(" ")),
        ] {
            let mut v = emu();
            v[k] = bad.clone();
            assert!(Manifest::from_addon(v, "t").is_err(), "{k}: {bad}");
        }
        let port = json!({ "id": "p", "name": "P", "kind": "port", "source": { "repo": "a/b" } });
        assert!(Manifest::from_addon(port, "t").is_err(), "a port needs games");
    }

    #[test]
    fn support_never_claims_more_than_the_entry_gives() {
        let mut v = json!({ "id": "p", "name": "P", "kind": "port", "source": { "repo": "a/b" },
            "games": [{ "platform": "n64", "title": "G" }],
            "builds": [{ "platform": "windows-x86_64", "glob": "*.zip" }] });
        let s = entry(v.clone()).support("windows-x86_64");
        assert!(s.install && !s.configure && !s.saves);
        assert_eq!(s.launch, Launch::Program);
        assert!(!entry(v.clone()).support("linux-x86_64").install);
        v["profile"] = json!({ "format": 1, "start": { "program": ["g.exe"], "args": ["{game}"] }, "game": { "label": "ROM" } });
        let s = entry(v.clone()).support("windows-x86_64");
        assert_eq!(s.launch, Launch::Direct);
        assert!(s.configure);
        v["unsupported"] = json!("Builds from source on your computer.");
        let s = entry(v).support("windows-x86_64");
        assert!(!s.install && s.notes[0].contains("source"));
    }
}
