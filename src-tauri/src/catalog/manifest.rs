//! One port or emulator, as the enabled Addons describe it, and what Romora can do with it here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::build::{Build, Method};
use super::saves::{SaveFormat, SaveLocation, SaveShape};
use super::setup::{Bios, Setup};
use super::source::{Source, SourceRef, clean_id, forge_host_ok, id_for, id_ok};
use super::{known_platform, platform_ids};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A game made native for the player's device: a recompilation, a port built from a
    /// decompilation, or a game-specific runtime. Older files say `recomp`.
    #[serde(alias = "recomp")]
    Port,
    Emulator,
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
    /// Ports: how the save looks inside the save folder, where the setup profile can't say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_shape: Option<SaveShape>,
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
        if self.save_shape.as_ref().is_some_and(|s| !s.is_valid()) {
            return Err(format!("{who}: save_shape needs files and a folder, relative and without `..`"));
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
