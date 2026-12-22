//! The player's library: where things live, the config, and the RomM game list.
//! Downloading lives in `downloads`. The Tauri commands the UI calls are split by topic:
//!
//! - `setup`: choosing RomM or a folder, signing in, BIOS source, preferences
//! - `games`: listing games, covers and the details panel
//! - `romm_saves`: the saves list from RomM
//! - `disk`: space used and removing local copies
//! - `tokens`: keeping RomM sign-in tokens in the system keychain, out of config.json

mod disk;
mod games;
mod romm_saves;
mod setup;
mod tokens;
pub mod order;

pub use disk::*;
pub use games::*;
pub use romm_saves::*;
pub use setup::*;
use crate::locks::MutexExt;
use tokens::{attach_romm_tokens, changed_tokens, client_tokens, revocations, romm_tokens};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::config::{AppConfig, LibrarySource, RommAuth, SourceConfig};
use crate::romm::{self, Rom};
use crate::secrets::{self, SecretStore};
use crate::sources::{RomSource, Source};
use crate::storage::Place;

pub struct Library {
    #[allow(dead_code)]
    pub(crate) app_handle: AppHandle,
    config_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    config: Mutex<AppConfig>,
    secrets: Arc<dyn SecretStore>,
    roms: Mutex<Vec<Rom>>,
    /// Game lists of added RomM sources, by source id.
    source_roms: Mutex<HashMap<String, Vec<Rom>>>,
    /// Set while a storage location is being moved.
    pub moving: AtomicBool,
    /// Held while a RomM sign-in is read and refreshed (see [`Library::romm_auth`]).
    romm_refresh: tokio::sync::Mutex<()>,
}

impl Library {
    pub fn new(app: &AppHandle, secrets: Arc<dyn SecretStore>) -> Self {
        let paths = app.path();
        let config_dir = paths.app_config_dir().expect("config dir");
        let data_dir = paths.app_data_dir().expect("data dir");
        let cache_dir = paths.app_cache_dir().expect("cache dir");
        let mut config = AppConfig::load(&config_dir);
        if attach_romm_tokens(&mut config, &*secrets) {
            // The tokens are in the secret store now; rewrite config.json without them.
            let _ = config.save(&config_dir);
        }
        let downloads = config.folders.get(&Place::Roms).or(config.download_dir.as_ref()).cloned().unwrap_or_else(|| data_dir.join(Place::Roms.default_name()));
        let before = romm_tokens(&mut config);
        config.single_romm(&downloads);
        let changes = changed_tokens(before, romm_tokens(&mut config));
        let stored = changes.iter().filter_map(|(key, value)| value.as_ref().map(|value| (key, value)))
            .all(|(key, value)| secrets::set_json(&*secrets, key, value).is_ok());
        if stored && config.save(&config_dir).is_ok() {
            for (key, value) in changes {
                if value.is_none() { let _ = secrets.delete(&key); }
            }
        }
        Self {
            app_handle: app.clone(),
            config_dir,
            data_dir,
            cache_dir,
            config: Mutex::new(config),
            secrets,
            roms: Mutex::new(Vec::new()),
            source_roms: Mutex::new(HashMap::new()),
            moving: AtomicBool::new(false),
            romm_refresh: tokio::sync::Mutex::new(()),
        }
    }

    pub fn default_folder(&self, place: Place) -> PathBuf {
        if place == Place::Shortcuts {
            // Other front ends read them, so not inside Romora's own app data: Romora's shared
            // folder on Android (once "All files access" is allowed), the Desktop itself on
            // desktops, where they sit side by side (shortcuts.rs).
            #[cfg(target_os = "android")]
            if let Some(shared) = crate::platform::applications::shared_root(&self.app_handle) {
                return shared.join("Shortcuts");
            }
            #[cfg(desktop)]
            {
                // Earlier versions used Documents: shortcuts already made there stay where front
                // ends were pointed at them.
                let earlier = dirs::document_dir().map(|d| d.join("Romora Shortcuts"));
                if let Some(earlier) = earlier.filter(|d| d.join(crate::shortcuts::MANIFEST).is_file()) {
                    return earlier;
                }
                if let Some(desktop) = crate::shortcuts::desktop_dir() {
                    return desktop;
                }
                if let Some(docs) = dirs::document_dir() {
                    return docs.join("Romora Shortcuts");
                }
            }
        }
        self.data_dir.join(place.default_name())
    }

    /// Where Add ROMs copies games to. It becomes a folder source of its own.
    pub(crate) fn imported_games_root(&self) -> PathBuf {
        self.data_dir.join("imported-games")
    }

    /// Where a kind of file lives now: the player's choice, or the default.
    pub fn folder(&self, place: Place) -> PathBuf {
        let cfg = self.config.locked();
        self.configured_folder(&cfg, place)
    }

    fn configured_folder(&self, cfg: &AppConfig, place: Place) -> PathBuf {
        let legacy = if place == Place::Roms { cfg.download_dir.as_ref() } else { None };
        cfg.folders.get(&place).or(legacy).cloned().unwrap_or_else(|| self.default_folder(place))
    }

    pub fn set_folder(&self, place: Place, path: Option<PathBuf>) -> Result<(), String> {
        self.update_config(|c| {
            if place == Place::Roms {
                c.download_dir = None;
                if let Some(LibrarySource::Downloaded { path: root }) = &mut c.source {
                    *root = path.clone().unwrap_or_else(|| self.default_folder(place));
                }
            }
            match path {
                Some(p) => c.folders.insert(place, p),
                None => c.folders.remove(&place),
            };
        })
    }

    /// Recomps and emulators installed before locations were configurable.
    pub fn legacy_apps_dir(&self) -> PathBuf {
        self.data_dir.join("apps")
    }

    fn download_dir(&self) -> PathBuf {
        self.folder(Place::Roms)
    }

    /// The current setup, with RomM tokens attached (bug reports use it to scrub them).
    pub(crate) fn secrets(&self) -> Arc<dyn SecretStore> {
        self.secrets.clone()
    }

    pub(crate) fn config(&self) -> AppConfig {
        self.config.locked().clone()
    }

    pub(crate) fn settings(&self) -> crate::settings::Settings {
        self.config.locked().settings.clone()
    }

    /// Whether Romora may delete game files or saves on this device. Off by default without
    /// RomM, so a local folder's games and saves are never removed by accident.
    pub(crate) fn may_delete_local(&self) -> bool {
        let cfg = self.config.locked();
        cfg.settings.allow_delete_local.unwrap_or_else(|| romm_set_up(&cfg))
    }

    /// Saves always stay local; a configured RomM account additionally syncs them.
    pub(crate) fn saves_on_romm(&self) -> bool {
        let cfg = self.config.locked();
        romm_set_up(&cfg)
    }

    /// RomM games known so far. Starts from the list saved last time, so the library (and every
    /// installed game) is there at once and without a connection; only the very first run waits
    /// for the server. `fetch_roms` brings it up to date.
    pub(crate) async fn roms(&self) -> Result<Vec<Rom>, String> {
        if self.roms.locked().is_empty() {
            match self.saved_roms() {
                Some(saved) => *self.roms.locked() = saved,
                None => {
                    self.fetch_roms().await?;
                }
            }
        }
        Ok(self.roms.locked().clone())
    }

    /// Asks RomM for the whole list again and keeps it, in memory and on disk.
    pub(crate) async fn fetch_roms(&self) -> Result<Vec<Rom>, String> {
        let auth = self.romm_auth().await?;
        let roms = romm::list_roms(&auth).await?;
        let cfg = self.config.locked();
        let current = match (&cfg.source, &cfg.romm) {
            (Some(LibrarySource::Romm(a)), _) => Some(a),
            (_, separate) => separate.as_ref(),
        };
        if !current.is_some_and(|a| a.url == auth.url && a.username == auth.username) {
            return Err("The RomM connection changed while loading games.".into());
        }
        save_json(&self.roms_file(), &roms);
        *self.roms.locked() = roms.clone();
        Ok(roms)
    }

    /// Whether a RomM list is loaded in memory.
    pub(crate) fn has_roms(&self) -> bool {
        !self.roms.locked().is_empty()
    }

    fn roms_file(&self) -> PathBuf {
        self.cache_dir.join("romm-games.json")
    }

    /// The RomM list saved by the last successful fetch.
    pub(crate) fn saved_roms(&self) -> Option<Vec<Rom>> {
        let roms: Vec<Rom> = serde_json::from_slice(&std::fs::read(self.roms_file()).ok()?).ok()?;
        (!roms.is_empty()).then_some(roms)
    }

    /// Changes the config and saves it. RomM tokens never reach `config.json`: any sign-in
    /// that `f` adds, refreshes or removes is mirrored into the secret store first.
    pub(crate) fn update_config(&self, f: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
        let mut cfg = self.config.locked();
        let before = romm_tokens(&mut cfg);
        let clients_before = client_tokens(&mut cfg);
        f(&mut cfg);
        let downloads = self.configured_folder(&cfg, Place::Roms);
        cfg.single_romm(&downloads);
        let after = romm_tokens(&mut cfg);
        for (key, new) in changed_tokens(before, after) {
            match new {
                Some(t) => secrets::set_json(&*self.secrets, &key, &t)?,
                None => self.secrets.delete(&key)?,
            }
        }
        for (url, with, id) in revocations(clients_before, &mut cfg) {
            tauri::async_runtime::spawn(romm::revoke_client_token(url, with, id));
        }
        cfg.save(&self.config_dir)
    }

    /// A RomM sign-in with a fresh access token, persisted if it was refreshed.
    pub(crate) async fn romm_auth(&self) -> Result<RommAuth, String> {
        // RomM refresh tokens work once: refreshing the same sign-in from two requests at
        // once signs one of them out. Read and refresh under one lock.
        let _refreshing = self.romm_refresh.lock().await;
        let (mut auth, from_source) = {
            let cfg = self.config.locked();
            match (&cfg.source, &cfg.romm) {
                (Some(LibrarySource::Romm(a)), _) => (a.clone(), true),
                (_, Some(a)) => (a.clone(), false),
                _ => return Err("RomM is not set up".into()),
            }
        };
        if !auth.signed_in() {
            return Err("Your RomM sign-in is missing. Sign in again from Settings.".into());
        }
        if romm::ensure_fresh(&mut auth).await? {
            let saved = auth.clone();
            self.update_config(|c| {
                if from_source {
                    c.source = Some(LibrarySource::Romm(saved))
                } else {
                    c.romm = Some(saved)
                }
            })?;
        }
        Ok(auth)
    }

    pub(crate) fn rom(&self, id: &str) -> Result<Rom, String> {
        let rom_id: i64 = id
            .strip_prefix("romm:")
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| format!("unknown game {id}"))?;
        self.roms
            .locked()
            .iter()
            .find(|r| r.id == rom_id)
            .cloned()
            .ok_or_else(|| format!("unknown game {id}"))
    }

    /// The game list of one source: the first source's list, or an added RomM server's
    /// (cached on disk, so it is there offline).
    pub(crate) async fn roms_for_source(&self, source_id: &str, refresh: bool) -> Result<Vec<Rom>, String> {
        if source_id == AppConfig::PRIMARY {
            if refresh {
                // Offline or the server is down: keep the list already here rather than lose it.
                if let Err(e) = self.fetch_roms().await {
                    if !self.has_roms() && self.saved_roms().is_none() {
                        return Err(e);
                    }
                }
            }
            return self.roms().await;
        }
        if !refresh {
            if let Some(roms) = self.source_roms.locked().get(source_id).cloned() {
                return Ok(roms);
            }
        }
        let cache_file = self.cache_dir.join("source-catalogs").join(format!("{}.json", sanitize(source_id)));
        let cached = || std::fs::read(&cache_file).ok().and_then(|b| serde_json::from_slice::<Vec<Rom>>(&b).ok());
        if !refresh {
            if let Some(roms) = cached() {
                self.source_roms.locked().insert(source_id.to_string(), roms.clone());
                return Ok(roms);
            }
        }
        let fetched = match self.romm_auth_for_source(source_id).await {
            Ok(auth) => romm::list_roms(&auth).await,
            Err(e) => Err(e),
        };
        let roms = match fetched {
            Ok(roms) => {
                save_json(&cache_file, &roms);
                roms
            }
            Err(e) => cached().ok_or(e)?,
        };
        self.source_roms.locked().insert(source_id.to_string(), roms.clone());
        Ok(roms)
    }

    pub(crate) fn forget_source_roms(&self, source_id: &str) {
        if source_id == AppConfig::PRIMARY {
            self.forget_roms();
        } else {
            self.source_roms.locked().remove(source_id);
            let _ = std::fs::remove_file(self.cache_dir.join("source-catalogs").join(format!("{}.json", sanitize(source_id))));
        }
    }

    pub(crate) fn source_config(&self, source_id: &str) -> Option<SourceConfig> {
        self.config.locked().all_sources().into_iter().find(|s| s.id == source_id)
    }

    /// One game of a source, from its loaded list.
    pub(crate) fn rom_for_source(&self, source_id: &str, id: &str) -> Result<Rom, String> {
        if source_id == AppConfig::PRIMARY {
            return self.rom(id);
        }
        let remote_id = id
            .strip_prefix(&format!("source:{source_id}:romm:"))
            .and_then(|n| n.parse::<i64>().ok())
            .ok_or_else(|| format!("unknown game {id}"))?;
        self.source_roms
            .locked()
            .get(source_id)
            .and_then(|v| v.iter().find(|r| r.id == remote_id).cloned())
            .ok_or_else(|| format!("unknown game {id}"))
    }

    /// A fresh sign-in for one source; the first source uses [`Library::romm_auth`].
    pub(crate) async fn romm_auth_for_source(&self, source_id: &str) -> Result<RommAuth, String> {
        if source_id == AppConfig::PRIMARY {
            return self.romm_auth().await;
        }
        let _refreshing = self.romm_refresh.lock().await;
        let mut auth = match self.source_config(source_id).map(|s| s.source) {
            Some(LibrarySource::Romm(auth)) => auth,
            Some(LibrarySource::Local { .. } | LibrarySource::Downloaded { .. } | LibrarySource::SafFolder { .. }) => return Err("This source is not a RomM server".into()),
            None => return Err("This RomM source was removed".into()),
        };
        if !auth.signed_in() {
            return Err("Your RomM sign-in is missing. Add the server again from Settings.".into());
        }
        if romm::ensure_fresh(&mut auth).await? {
            let saved = auth.clone();
            self.update_config(|c| {
                if let Some(source) = c.sources.iter_mut().find(|s| s.id == source_id) {
                    source.source = LibrarySource::Romm(saved);
                }
            })?;
        }
        Ok(auth)
    }

    /// Where a RomM game of a source is downloaded to. Added sources get their own folder,
    /// so two servers with the same file never collide.
    pub(crate) fn source_rom_local_path(&self, source_id: &str, rom: &Rom) -> PathBuf {
        if source_id == AppConfig::PRIMARY {
            return self.rom_local_path(rom);
        }
        let mut name = sanitize(&rom.fs_name);
        if rom.has_multiple_files && !name.to_lowercase().ends_with(".zip") {
            name.push_str(".zip");
        }
        self.download_dir().join("sources").join(sanitize(source_id)).join(sanitize(&rom.platform_slug)).join(name)
    }

    pub(crate) fn rom_local_path(&self, rom: &Rom) -> PathBuf {
        let mut name = sanitize(&rom.fs_name);
        if rom.has_multiple_files && !name.to_lowercase().ends_with(".zip") {
            name.push_str(".zip");
        }
        self.download_dir().join(sanitize(&rom.platform_slug)).join(name)
    }
}

pub use crate::sources::{Game, GameFile};

impl Library {
    /// The source games come from now, if one is set up.
    pub fn source(&self) -> Option<Source> {
        self.source_config(AppConfig::PRIMARY).as_ref().map(Source::from_config)
    }

    /// Every source, in the player's order (Settings › Library › Games).
    pub fn sources(&self) -> Vec<Source> {
        order::sources_in_order(&self.config.locked()).iter().map(Source::from_config).collect()
    }

    /// The source a game id belongs to: `source:<id>:...` for added sources, plain ids for
    /// the first one.
    pub fn source_for_game(&self, id: &str) -> Result<Source, String> {
        let source_id = source_id_of(id);
        self.source_config(source_id).as_ref().map(Source::from_config).ok_or_else(|| format!("unknown game {id}"))
    }

    /// Looks a game up by id, from RomM or the local folder.
    pub async fn game_file(&self, id: &str) -> Result<GameFile, String> {
        self.source_for_game(id)?.game_file(self, id).await
    }

    /// Artwork providers to try for a game: its pinned one, or the order from Settings.
    pub(crate) fn artwork_order(&self, id: &str) -> Vec<crate::settings::ArtworkSource> {
        let cfg = self.config.locked();
        if let Some(source) = cfg.artwork_choices.get(id).copied() {
            return vec![source];
        }
        cfg.settings.artwork().order
    }

    /// The cover already cached for a game: a custom one, the pinned provider's, or the
    /// first in the configured order.
    pub(crate) fn cached_artwork(&self, id: &str) -> Option<PathBuf> {
        let custom = crate::sources::artwork::custom_cache_file(self, id);
        if custom.is_file() {
            return Some(custom);
        }
        let pinned = self.config.locked().artwork_choices.get(id).copied();
        if let Some(source) = pinned {
            return crate::sources::artwork::cached_from(self, id, source, crate::sources::artwork::ArtSize::Small);
        }
        crate::sources::artwork::cached(self, id)
    }

    /// Drops the RomM game list, in memory and on disk, e.g. when the server changes.
    pub(crate) fn forget_roms(&self) {
        self.roms.locked().clear();
        let _ = std::fs::remove_file(self.roms_file());
    }

    pub(crate) fn covers_dir(&self) -> PathBuf {
        self.cache_dir.join("covers")
    }
}

/// The source id inside a game id: `source:<id>:romm:7` → `<id>`; plain ids belong to the
/// first source.
pub(crate) fn source_id_of(game_id: &str) -> &str {
    game_id
        .strip_prefix("source:")
        .and_then(|rest| rest.split_once(':'))
        .map(|(id, _)| id)
        .unwrap_or(AppConfig::PRIMARY)
}

/// Keeps a server-supplied name from escaping its folder.
pub(crate) fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() { "_".into() } else { trimmed.to_string() }
}

/// Writes JSON next to the file and renames it over, so a crash never leaves half a file.
/// Best effort: a cache that can't be written only costs a slower start.
fn save_json<T: Serialize + ?Sized>(path: &Path, value: &T) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec(value) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// Whether a RomM sign-in exists, as the game source or alongside folders.
fn romm_set_up(cfg: &AppConfig) -> bool {
    matches!(cfg.source, Some(LibrarySource::Romm(_))) || cfg.romm.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_lists_read_back_and_leave_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("romora-save-json-{}", std::process::id()));
        let file = dir.join("romm-games.json");
        save_json(&file, &vec![1, 2, 3]);
        let back: Vec<i32> = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(back, vec![1, 2, 3]);
        assert!(!file.with_extension("json.tmp").exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn game_ids_route_to_their_source() {
        assert_eq!(source_id_of("romm:7"), "legacy");
        assert_eq!(source_id_of("local:snes/Mario.sfc"), "legacy");
        assert_eq!(source_id_of("source:src-a:romm:7"), "src-a");
        assert_eq!(source_id_of("source:src-b:local:snes/x.sfc"), "src-b");
    }

    #[test]
    fn sanitize_blocks_traversal() {
        assert_eq!(sanitize("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(sanitize(".."), "_");
        assert_eq!(sanitize("Mario (USA).z64"), "Mario (USA).z64");
    }
}
