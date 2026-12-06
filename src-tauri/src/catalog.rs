//! Recomp and emulator manifests from `catalog/`. See `docs/catalog-format.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::settings::PerWindowMode;

pub mod live;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    /// `owner/repo`, on GitHub unless `forge` names another server.
    pub github: String,
    /// Host name of the Forgejo or Gitea server the repository lives on instead of GitHub,
    /// e.g. `git.eden-emu.dev`. Its releases API has the same shape as GitHub's.
    #[serde(default)]
    pub forge: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Build {
    pub platform: String,
    /// Regular expression matched against the release's file names.
    #[serde(default)]
    pub asset: String,
    /// A download outside the release's files, for projects that publish their builds on their
    /// own server: `{version}` is the latest release's tag without a leading `v`. Used instead
    /// of `asset`.
    #[serde(default)]
    pub url: Option<String>,
    /// Other `owner/repo` for this platform, when a project publishes per-platform repos.
    #[serde(default)]
    pub github: Option<String>,
    /// File to run, inside the download. Found automatically when left out.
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
/// save folder, controller, fullscreen. See `docs/catalog-format.md`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Setup {
    /// Format of the config file. Needed when `config` lists any file.
    #[serde(default)]
    pub format: Option<ConfigFormat>,
    /// Config file per platform id. Platforms left out get no config written.
    #[serde(default)]
    pub config: BTreeMap<String, String>,
    /// Windows: created next to the program to turn on portable mode, so everything the
    /// emulator keeps stays in Romora's install. A name ending in `/` is a folder, any other
    /// an empty file.
    #[serde(default)]
    pub portable: Vec<String>,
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
}

impl Setup {
    /// The config file template for a platform id, if this setup writes one there.
    pub fn config_for(&self, platform: &str) -> Option<&str> {
        lookup(&self.config, platform).map(String::as_str)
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
    /// ending in `/` keeps the file's own name.
    #[serde(default)]
    pub place: BTreeMap<String, String>,
}

impl Bios {
    /// Where this file goes on a platform, if anywhere.
    pub fn place_for(&self, platform: &str) -> Option<&str> {
        lookup(&self.place, platform).or_else(|| self.place.get("*")).map(String::as_str)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveLocation {
    pub platform: String,
    pub path: String,
    /// Which files in that folder are this game's.
    #[serde(default)]
    pub matching: SaveMatching,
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
}

/// A game a recomp is built from. The player's ROM of this game is used to set it up.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameRef {
    /// RomM platform slug, e.g. `n64`.
    pub platform: String,
    pub title: String,
    /// Accepted ROM hashes (lowercase hex). Empty means any ROM of this title.
    #[serde(default)]
    pub sha1: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub kind: Kind,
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
    /// Ports: RecompHaven's quality tier, when it lists the port. Emulators: set by hand,
    /// e.g. `D` for an experimental one that should rank after a mature one.
    #[serde(default)]
    pub tier: Option<Tier>,
    #[serde(default)]
    pub homepage: Option<String>,
    /// When the entry joined the catalog (YYYY-MM-DD), for the Store's "New" picks.
    #[serde(default)]
    pub added: Option<String>,
    /// A picture inside the entry's own repository (`source.github`): a port's or an emulator's
    /// app icon, shown on its Store tile. A path in the repo, never a URL, so it can only come
    /// from the project itself; fetched when shown, never bundled.
    #[serde(default)]
    pub art: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    pub source: Source,
    #[serde(default)]
    pub builds: Vec<Build>,
    #[serde(default)]
    pub saves: Vec<SaveLocation>,
    /// The consoles it plays have no in-game saves, so there is nothing to sync.
    #[serde(default)]
    pub no_saves: bool,
    /// Why Romora can't sync its saves (on the platforms where nothing points it at the save
    /// folder), shown to the player, e.g. "it keeps saves as folders per game.".
    #[serde(default)]
    pub saves_note: Option<String>,
    /// Ports: the games this is a port of.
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
    /// Oldest Romora version that reads this entry correctly, e.g. `0.2.0`, for an entry that
    /// uses a field older apps would silently ignore. Older apps hide it after a catalog update.
    #[serde(default)]
    pub min_app: Option<String>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let m: Manifest = toml::from_str(text).map_err(|e| e.to_string())?;
        m.validate()?;
        Ok(m)
    }

    fn validate(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty()
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !id_ok || self.id == "bios" {
            return Err(format!("invalid id `{}`: use lowercase letters, digits and `-`", self.id));
        }
        crate::autosetup::validate(self).map_err(|e| format!("{}: {e}", self.id))?;
        if !self.source.github.contains('/') {
            return Err(format!("{}: source.github must be `owner/repo`", self.id));
        }
        if let Some(host) = &self.source.forge {
            if !forge_host_ok(host) {
                return Err(format!("{}: source.forge must be a host name such as `git.example.org`", self.id));
            }
            if self.art.is_some() {
                return Err(format!("{}: `art` is only read from GitHub repositories", self.id));
            }
        }
        if let Some(v) = &self.min_app {
            semver::Version::parse(v).map_err(|e| format!("{}: min_app `{v}` is not a version: {e}", self.id))?;
        }
        if let Some(art) = &self.art {
            art_path_ok(art).map_err(|e| format!("{}: art {e}", self.id))?;
        }
        for b in &self.builds {
            if !known_platform(&b.platform) {
                return Err(format!("{}: unknown platform `{}`", self.id, b.platform));
            }
            // `[builds.android]` belongs to the `[[builds]]` table right above it, so it is easy to
            // attach to the wrong build by putting it after another one.
            if b.android.is_some() && b.platform != "android" {
                return Err(format!("{}: [builds.android] belongs right below the android build, not {}", self.id, b.platform));
            }
            match &b.url {
                Some(url) if !url.starts_with("https://") => {
                    return Err(format!("{}: url for {} must start with https://", self.id, b.platform));
                }
                Some(_) if !b.asset.is_empty() => {
                    return Err(format!("{}: give either asset or url for {}, not both", self.id, b.platform));
                }
                Some(_) => {}
                None => {
                    regex_lite::Regex::new(&b.asset)
                        .map_err(|e| format!("{}: asset pattern for {} is not valid: {e}", self.id, b.platform))?;
                }
            }
            if let Some(a) = &b.android {
                if let Some(c) = &a.config {
                    if !c.file.starts_with("{shared}/") || c.file.contains("..") {
                        return Err(format!("{}: [builds.android.config] file must be inside {{shared}}/", self.id));
                    }
                }
            }
        }
        match self.kind {
            Kind::Port if self.games.is_empty() => {
                Err(format!("{}: a port must list at least one [[games]] entry", self.id))
            }
            Kind::Emulator if self.systems.is_empty() => {
                Err(format!("{}: an emulator must list its systems", self.id))
            }
            Kind::Emulator if self.method.is_some() => {
                Err(format!("{}: `method` is only for ports", self.id))
            }
            _ => Ok(()),
        }
    }

    /// Where to fetch `art` from: the file in the port's repository, on its default branch.
    pub fn art_url(&self) -> Option<reqwest::Url> {
        if self.source.forge.is_some() {
            return None;
        }
        let art = self.art.as_deref().filter(|a| art_path_ok(a).is_ok())?;
        let mut url = reqwest::Url::parse("https://raw.githubusercontent.com/").ok()?;
        {
            let mut path = url.path_segments_mut().ok()?;
            path.pop_if_empty();
            path.extend(self.source.github.split('/'));
            path.push("HEAD");
            path.extend(art.split('/'));
        }
        Some(url)
    }

    /// The build for a platform id such as `windows-x86_64` or `android`.
    ///
    /// A Mac also takes a build listed for plain `macos` (universal, or one Rosetta runs).
    /// Whether an app of this version reads the entry correctly (see `min_app`).
    pub fn readable_by(&self, app: &semver::Version) -> bool {
        self.min_app.as_deref().and_then(|v| semver::Version::parse(v).ok()).is_none_or(|min| *app >= min)
    }

    pub fn build_for(&self, platform: &str) -> Option<&Build> {
        platform_ids(platform).find_map(|p| self.builds.iter().find(|b| b.platform == p))
    }
}

/// Picture types an `art` path may name.
pub const ART_TYPES: &[&str] = &["png", "jpg", "jpeg", "webp", "svg"];

/// An `art` path: relative, inside the repository, and a picture.
/// A bare host name: letters, digits, `-` and dots, with at least one dot.
fn forge_host_ok(host: &str) -> bool {
    host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

fn art_path_ok(art: &str) -> Result<(), String> {
    let ext = art.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let inside = !art.is_empty()
        && !art.starts_with('/')
        && art.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
        && art.chars().all(|c| c.is_ascii_alphanumeric() || "._-/@ ".contains(c));
    if !inside {
        return Err(format!("`{art}` must be a plain path inside the repository"));
    }
    if !ART_TYPES.contains(&ext.as_str()) {
        return Err(format!("`{art}` must be one of {}", ART_TYPES.join(", ")));
    }
    Ok(())
}

/// Every file in catalog/, listed by build.rs.
const BUNDLED_FILES: &[&str] = include!(concat!(env!("OUT_DIR"), "/catalog_files.rs"));

/// Manifests shipped inside the app: the catalog until a newer one is downloaded (`live`).
/// Parsed once. A bad entry is logged and left out rather than crashing the app; the
/// `every_bundled_file_parses` test keeps one from shipping.
pub fn bundled() -> Vec<Manifest> {
    static PARSED: std::sync::OnceLock<Vec<Manifest>> = std::sync::OnceLock::new();
    PARSED
        .get_or_init(|| {
            BUNDLED_FILES
                .iter()
                .filter_map(|t| Manifest::parse(t).map_err(|e| log::error!("Skipping a bad catalog entry: {e}")).ok())
                .collect()
        })
        .clone()
}

/// The downloaded catalog in use, once one is (see `live`).
static CURRENT: std::sync::RwLock<Option<std::sync::Arc<Vec<Manifest>>>> = std::sync::RwLock::new(None);

/// Every catalog entry the app knows: the latest downloaded catalog, else the bundled one.
pub fn all() -> Vec<Manifest> {
    match &*CURRENT.read().unwrap() {
        Some(current) => current.as_ref().clone(),
        None => bundled(),
    }
}

/// Puts a verified, downloaded catalog in place of the current one.
fn replace(manifests: Vec<Manifest>) {
    *CURRENT.write().unwrap() = Some(std::sync::Arc::new(manifests));
}

/// Platform id of the running build, as used in `[[builds]]`.
pub fn current_platform() -> &'static str {
    crate::platform::current().catalog_id
}

/// The ids a device's platform answers to in the catalog, most specific first: a Mac takes
/// `macos-aarch64` (or `macos-x86_64`) builds, then `macos` ones, which are universal.
pub fn platform_ids(platform: &str) -> impl Iterator<Item = &str> {
    let family = platform.strip_prefix("macos-").map(|_| "macos");
    std::iter::once(platform).chain(family)
}

/// The value for a platform id in a per-platform table, following `platform_ids`.
fn lookup<'a, V>(table: &'a BTreeMap<String, V>, platform: &str) -> Option<&'a V> {
    platform_ids(platform).find_map(|p| table.get(p))
}

/// Whether `id` is a platform id manifests may use.
pub fn known_platform(id: &str) -> bool {
    const KNOWN: &[&str] = &[
        "windows-x86_64", "linux-x86_64", "linux-aarch64", "android", "macos", "macos-aarch64", "macos-x86_64",
    ];
    KNOWN.contains(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macs_fall_back_to_universal_builds() {
        let text = r#"
            id = "x"
            name = "X"
            kind = "emulator"
            systems = ["psx"]
            [source]
            github = "a/b"
            [[builds]]
            platform = "macos"
            asset = 'universal'
            [[builds]]
            platform = "macos-x86_64"
            asset = 'intel'
        "#;
        let m = Manifest::parse(text).unwrap();
        assert_eq!(m.build_for("macos-aarch64").unwrap().asset, "universal");
        assert_eq!(m.build_for("macos-x86_64").unwrap().asset, "intel");
        assert!(m.build_for("linux-x86_64").is_none());
        assert_eq!(platform_ids("linux-x86_64").collect::<Vec<_>>(), ["linux-x86_64"]);
    }

    #[test]
    fn rejects_unknown_platform() {
        let text = r#"
            id = "x"
            name = "X"
            kind = "emulator"
            systems = ["psx"]
            [source]
            github = "a/b"
            [[builds]]
            platform = "mac"
            asset = 'x'
        "#;
        assert!(Manifest::parse(text).is_err());
    }

    #[test]
    fn android_launch_sits_below_the_android_build() {
        let misplaced = r#"
            id = "x"
            name = "X"
            kind = "emulator"
            systems = ["gba"]
            [source]
            github = "a/b"
            [[builds]]
            platform = "android"
            asset = 'x'
            [[builds]]
            platform = "macos"
            asset = 'y'
            [builds.android]
            package = "a.b"
        "#;
        let e = Manifest::parse(misplaced).unwrap_err();
        assert!(e.contains("[builds.android]"), "{e}");
        let placed = misplaced.replace("[[builds]]\n            platform = \"macos\"\n            asset = 'y'\n", "") + "\n[[builds]]\nplatform = \"macos\"\nasset = 'y'\n";
        let m = Manifest::parse(&placed).unwrap();
        assert_eq!(m.build_for("android").unwrap().android.as_ref().unwrap().package, "a.b");
        assert!(m.build_for("macos").unwrap().android.is_none());
    }

    #[test]
    fn every_bundled_file_parses() {
        for text in BUNDLED_FILES {
            if let Err(e) = Manifest::parse(text) {
                panic!("{e}\n{}", text.lines().take(3).collect::<Vec<_>>().join("\n"));
            }
        }
    }

    #[test]
    fn bundled_catalog_parses() {
        let all = bundled();
        assert!(all.iter().any(|m| m.kind == Kind::Port));
        assert!(all.iter().filter(|m| m.kind == Kind::Port).all(|m| m.method.is_some()), "every port says its method");
        assert!(all.iter().any(|m| m.kind == Kind::Emulator));
    }

    #[test]
    fn old_recomp_kind_reads_as_port() {
        let text = r#"
            id = "x"
            name = "X"
            kind = "recomp"
            method = "decomp"
            requires = "Your own US ROM"
            [source]
            github = "a/b"
            [[games]]
            platform = "n64"
            title = "X"
        "#;
        let m = Manifest::parse(text).unwrap();
        assert_eq!(m.kind, Kind::Port);
        assert_eq!(m.method, Some(Method::Decomp));
    }

    #[test]
    fn aliases_are_optional_and_read_when_given() {
        let all = bundled();
        let soh = all.iter().find(|m| m.id == "shipwright").expect("shipwright in catalog");
        assert!(soh.aliases.iter().any(|a| a == "SoH"));
        let text = r#"
            id = "x"
            name = "X"
            kind = "emulator"
            systems = ["nes"]
            [source]
            github = "a/b"
        "#;
        assert!(Manifest::parse(text).unwrap().aliases.is_empty());
    }

    #[test]
    fn art_is_a_picture_inside_the_port_repo() {
        let with = |art: &str| {
            Manifest::parse(&format!(
                "id = \"x\"\nname = \"X\"\nkind = \"emulator\"\nsystems = [\"nes\"]\nart = \"{art}\"\n[source]\ngithub = \"a/b\"\n"
            ))
        };
        let ok = with("icons/512 px.png").unwrap();
        assert_eq!(ok.art_url().unwrap().as_str(), "https://raw.githubusercontent.com/a/b/HEAD/icons/512%20px.png");
        for bad in ["../secret.png", "/abs.png", "https://evil.example/x.png", "icons/app.exe", "a//b.png", "icons/x?.png"] {
            assert!(with(bad).is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn rejects_port_without_games() {
        let text = r#"
            id = "x"
            name = "X"
            kind = "recomp"
            [source]
            github = "a/b"
        "#;
        assert!(Manifest::parse(text).is_err());
    }

    #[test]
    fn rejects_bad_id() {
        let text = r#"
            id = "Bad Id"
            name = "X"
            kind = "emulator"
            systems = ["psx"]
            [source]
            github = "a/b"
        "#;
        assert!(Manifest::parse(text).is_err());
    }
}
