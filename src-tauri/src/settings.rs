//! User settings that change how Romora picks and syncs things.

use serde::{Deserialize, Serialize};

/// Which kind of option to put first on a game's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreferredKind {
    /// Rank purely by player scores.
    #[default]
    BestRated,
    Recomps,
    Emulators,
}

/// How emulators and ports open their game window on desktop. Each catalog entry says how to
/// ask for it (launch arguments, config values); entries that cannot are left as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    #[default]
    Fullscreen,
    /// A window without borders covering the screen. Most emulators' fullscreen already is
    /// one, so entries without their own borderless settings use their fullscreen ones.
    Borderless,
    Windowed,
}

/// Something per window mode, as written in a catalog entry. Every mode is optional.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerWindowMode<T> {
    pub fullscreen: Option<T>,
    pub borderless: Option<T>,
    pub windowed: Option<T>,
}

impl<T> Default for PerWindowMode<T> {
    fn default() -> Self {
        Self { fullscreen: None, borderless: None, windowed: None }
    }
}

impl<T> PerWindowMode<T> {
    /// What to use for `mode`: borderless falls back to fullscreen.
    pub fn get(&self, mode: WindowMode) -> Option<&T> {
        match mode {
            WindowMode::Fullscreen => self.fullscreen.as_ref(),
            WindowMode::Borderless => self.borderless.as_ref().or(self.fullscreen.as_ref()),
            WindowMode::Windowed => self.windowed.as_ref(),
        }
    }

    pub fn all(&self) -> impl Iterator<Item = &T> {
        [&self.fullscreen, &self.borderless, &self.windowed].into_iter().flatten()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtworkSource {
    Romm,
    /// Looked up online by the covers Addons in use (Settings › Addons), in their order.
    #[serde(alias = "libretro")]
    Online,
}

pub fn default_artwork_order() -> Vec<ArtworkSource> {
    vec![ArtworkSource::Romm, ArtworkSource::Online]
}

/// Reads a saved order, leaving out sources Romora no longer has (`local`, pictures beside the
/// game), so an older settings file still opens and the rest keeps its order.
fn known_artwork_order<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ArtworkSource>, D::Error> {
    let saved = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(saved.into_iter().filter_map(|s| serde_json::from_value(s).ok()).collect())
}

/// Reads the per-game pins the same way: a game pinned to a source that is gone follows the order.
pub(crate) fn known_artwork_choices<'de, D: serde::Deserializer<'de>>(d: D) -> Result<std::collections::BTreeMap<String, ArtworkSource>, D::Error> {
    let saved = std::collections::BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    Ok(saved.into_iter().filter_map(|(id, s)| Some((id, serde_json::from_value(s).ok()?))).collect())
}

pub fn valid_artwork_order(order: &[ArtworkSource]) -> bool {
    order.len() == 2 && default_artwork_order().iter().all(|s| order.contains(s))
}

/// Where BIOS, firmware and key files come from. The BIOS folder is always used; the order
/// says which copy wins when RomM's differs from the folder's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BiosFrom {
    Romm,
    Folder,
}

pub fn default_bios_order() -> Vec<BiosFrom> {
    vec![BiosFrom::Romm, BiosFrom::Folder]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtworkSettings {
    pub order: Vec<ArtworkSource>,
    pub online: bool,
}

impl Default for ArtworkSettings {
    fn default() -> Self {
        Self { order: default_artwork_order(), online: false }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Backups kept on this device per save file (each emulator's file has its own); older
    /// ones are deleted from this device. RomM keeps its copies.
    /// Stored under a new name since the default went from 5 to 10 (Pau, 2026-12-15): the
    /// old `backups_per_save` almost always held the old default, so it is not read.
    #[serde(default = "default_backups_per_save", rename = "backups_per_file")]
    pub backups_per_save: usize,
    /// What to do when the game's save has to be converted for the emulator starting.
    #[serde(default)]
    pub save_conversion: crate::save_formats::SaveChoice,
    #[serde(default)]
    pub preferred_kind: PreferredKind,
    /// Catalog ids the player always wants first when they apply, in order.
    #[serde(default)]
    pub preferred_ids: Vec<String>,
    /// Before covers and icons came from Addons, these switched them; read once by the Addons
    /// that took them over (their `legacy_switch`), then left alone.
    #[serde(default)]
    pub folder_artwork: bool,
    #[serde(default = "yes")]
    pub app_icons: bool,
    /// Desktop: fullscreen, borderless or windowed games.
    #[serde(default)]
    pub window_mode: WindowMode,
    #[serde(default = "default_artwork_order", deserialize_with = "known_artwork_order")]
    pub artwork_order: Vec<ArtworkSource>,
    /// Which Addon each project installs from, by project id, when several list it.
    #[serde(default)]
    pub source_choices: std::collections::BTreeMap<String, String>,
    /// BIOS: RomM first (its copy replaces a different one in the folder) or the folder
    /// first (RomM only fills in missing files).
    #[serde(default = "default_bios_order")]
    pub bios_order: Vec<BiosFrom>,
    /// Game sources by id, first asked first: when two have the same game, the first one's
    /// copy shows. Sources not in it follow in the order they were added.
    #[serde(default)]
    pub roms_order: Vec<String>,
    /// Downloads running at the same time (1 to 8).
    #[serde(default = "default_max_downloads")]
    pub max_downloads: usize,
    /// Total download speed limit in MB/s; 0 = no limit.
    #[serde(default)]
    pub max_speed_mbps: u32,
    /// Ports and emulators update themselves to their newest release.
    #[serde(default = "yes")]
    pub auto_update_apps: bool,
    /// Offer prerelease builds as updates. Installed prereleases and nightlies keep updating
    /// in their own channel either way; Romora never switches a channel by itself.
    #[serde(default)]
    pub prereleases: bool,
    /// Android: apps Romora installs get its save bridge, so their saves sync
    /// (platform/patched.rs). Stored under a new name since it became the default: the old
    /// `android_patching` almost always held the old default (off), so it is not read.
    #[serde(default = "yes", rename = "patch_android_apps")]
    pub android_patching: bool,
    /// Android: looks for new saves now and then without Romora open (background.rs).
    #[serde(default)]
    pub background_saves: bool,
    /// Android: keeps Romora running, with a notification, to sync a save as soon as its game
    /// closes, however it was opened.
    #[serde(default)]
    pub instant_saves: bool,
    /// Whether Romora may delete game files and saves on this device. Unset follows RomM:
    /// on with RomM (its copies stay safe there), off with only local folders.
    #[serde(default)]
    pub allow_delete_local: Option<bool>,
}

pub fn default_backups_per_save() -> usize {
    10
}

/// Backups per save file Settings accepts.
pub const BACKUPS_RANGE: std::ops::RangeInclusive<usize> = 1..=50;
/// Downloads at the same time Settings accepts.
pub const DOWNLOADS_RANGE: std::ops::RangeInclusive<usize> = 1..=8;

pub fn default_max_downloads() -> usize {
    2
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    /// Every setting at its default, as a settings file without it gets.
    fn default() -> Self {
        serde_json::from_str("{}").expect("every setting has a default")
    }
}

impl Settings {
    /// Backups kept per save file (10 when never set).
    pub fn backups_kept(&self) -> usize {
        if self.backups_per_save == 0 { default_backups_per_save() } else { self.backups_per_save }
    }

    /// The BIOS order, each place once.
    pub fn bios(&self) -> Vec<BiosFrom> {
        let ok = self.bios_order.len() == 2 && self.bios_order.contains(&BiosFrom::Romm) && self.bios_order.contains(&BiosFrom::Folder);
        if ok { self.bios_order.clone() } else { default_bios_order() }
    }

    pub fn max_downloads(&self) -> usize {
        self.max_downloads.clamp(*DOWNLOADS_RANGE.start(), *DOWNLOADS_RANGE.end())
    }

    pub fn artwork(&self) -> ArtworkSettings {
        ArtworkSettings {
            order: if valid_artwork_order(&self.artwork_order) { self.artwork_order.clone() } else { default_artwork_order() },
            online: crate::addons::pictures::covers_on(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_patching_is_on_unless_switched_off() {
        assert!(Settings::default().android_patching);
        // A settings file from the betas, where off was the default: it is not read.
        let old: Settings = serde_json::from_str(r#"{"app_container": true, "android_patching": false}"#).unwrap();
        assert!(old.android_patching);
        let off = Settings { android_patching: false, ..Settings::default() };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&off).unwrap()).unwrap();
        assert!(!back.android_patching, "switching it off lasts");
    }

    #[test]
    fn borderless_falls_back_to_fullscreen() {
        let both = PerWindowMode { fullscreen: Some(1), borderless: Some(2), windowed: None };
        assert_eq!(both.get(WindowMode::Borderless), Some(&2));
        let one = PerWindowMode { fullscreen: Some(1), ..Default::default() };
        assert_eq!(one.get(WindowMode::Borderless), Some(&1));
        assert_eq!(one.get(WindowMode::Windowed), None);
    }

    #[test]
    fn new_settings_start_at_their_defaults() {
        let s = Settings::default();
        assert_eq!(s.max_downloads(), 2);
        assert!(s.auto_update_apps);
        assert_eq!(s.max_speed_mbps, 0);
        assert_eq!(s.backups_kept(), 10);
        let old: Settings = serde_json::from_str(r#"{"backups_per_save":5}"#).unwrap();
        assert_eq!(old.backups_kept(), 10, "the old default gives way to the new one");
        assert_eq!(s.allow_delete_local, None, "unset follows RomM");
        assert_eq!(s.bios(), default_bios_order());
        let odd: Settings = serde_json::from_str(r#"{"max_downloads":40,"bios_order":["romm","romm"]}"#).unwrap();
        assert_eq!(odd.max_downloads(), 8);
        assert_eq!(odd.bios(), default_bios_order());
    }

    #[test]
    fn older_settings_files_open_fullscreen() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.window_mode, WindowMode::Fullscreen);
    }

    #[test]
    fn artwork_migrates_old_settings_and_rejects_duplicates() {
        let old: Settings = serde_json::from_str(r#"{"folder_artwork":true,"artwork_order":["libretro","local","romm"]}"#).unwrap();
        assert_eq!(old.artwork().order, [ArtworkSource::Online, ArtworkSource::Romm], "beside the game is gone, the rest keeps its order");
        assert!(!valid_artwork_order(&[ArtworkSource::Romm; 2]));
        assert!(!valid_artwork_order(&[]));
        let mut settings = Settings::default();
        settings.artwork_order = vec![ArtworkSource::Online, ArtworkSource::Romm];
        let restored: Settings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored.artwork().order, settings.artwork_order);
    }
}
