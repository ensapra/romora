//! The player's library: setup, listing games, covers and local copies.
//! Downloading lives in `downloads`.
//! Everything the UI calls lives here as Tauri commands.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::config::{AppConfig, BiosSource, LibrarySource, RommAuth, SaveTarget};
use crate::romm::{self, Rom};
use crate::secrets::{self, SecretStore};
use crate::sources::{RomSource, Source};
use crate::storage::Place;

pub struct Library {
    config_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    config: Mutex<AppConfig>,
    secrets: Arc<dyn SecretStore>,
    roms: Mutex<Vec<Rom>>,
    /// Set while a storage location is being moved.
    pub moving: AtomicBool,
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
        Self {
            config_dir,
            data_dir,
            cache_dir,
            config: Mutex::new(config),
            secrets,
            roms: Mutex::new(Vec::new()),
            moving: AtomicBool::new(false),
        }
    }

    pub fn default_folder(&self, place: Place) -> PathBuf {
        self.data_dir.join(place.default_name())
    }

    /// Where a kind of file lives now: the player's choice, or the default.
    pub fn folder(&self, place: Place) -> PathBuf {
        let cfg = self.config.lock().unwrap();
        let legacy = if place == Place::Roms { cfg.download_dir.clone() } else { None };
        cfg.folders.get(&place).cloned().or(legacy).unwrap_or_else(|| self.default_folder(place))
    }

    pub fn set_folder(&self, place: Place, path: Option<PathBuf>) -> Result<(), String> {
        self.update_config(|c| {
            if place == Place::Roms {
                c.download_dir = None;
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
    pub(crate) fn config(&self) -> AppConfig {
        self.config.lock().unwrap().clone()
    }

    pub(crate) fn settings(&self) -> crate::settings::Settings {
        self.config.lock().unwrap().settings.clone()
    }

    /// Whether saves should sync with RomM: chosen in setup, and a RomM sign-in exists.
    pub(crate) fn saves_on_romm(&self) -> bool {
        let cfg = self.config.lock().unwrap();
        cfg.save_target == SaveTarget::Romm && (matches!(cfg.source, Some(LibrarySource::Romm(_))) || cfg.romm.is_some())
    }

    /// RomM games known so far. Starts from the list saved last time, so the library (and every
    /// installed game) is there at once and without a connection; only the very first run waits
    /// for the server. `fetch_roms` brings it up to date.
    pub(crate) async fn roms(&self) -> Result<Vec<Rom>, String> {
        if self.roms.lock().unwrap().is_empty() {
            match self.saved_roms() {
                Some(saved) => *self.roms.lock().unwrap() = saved,
                None => {
                    self.fetch_roms().await?;
                }
            }
        }
        Ok(self.roms.lock().unwrap().clone())
    }

    /// Asks RomM for the whole list again and keeps it, in memory and on disk.
    pub(crate) async fn fetch_roms(&self) -> Result<Vec<Rom>, String> {
        let auth = self.romm_auth().await?;
        let roms = romm::list_roms(&auth).await?;
        save_json(&self.roms_file(), &roms);
        *self.roms.lock().unwrap() = roms.clone();
        Ok(roms)
    }

    /// Whether a RomM list is loaded in memory.
    pub(crate) fn has_roms(&self) -> bool {
        !self.roms.lock().unwrap().is_empty()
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
        let mut cfg = self.config.lock().unwrap();
        let before = romm_tokens(&mut cfg);
        f(&mut cfg);
        let after = romm_tokens(&mut cfg);
        for ((key, old), (_, new)) in before.iter().zip(after.iter()) {
            if old != new {
                match new {
                    Some(t) => secrets::set_json(&*self.secrets, key, t)?,
                    None => self.secrets.delete(key)?,
                }
            }
        }
        cfg.save(&self.config_dir)
    }

    /// A RomM sign-in with a fresh access token, persisted if it was refreshed.
    pub(crate) async fn romm_auth(&self) -> Result<RommAuth, String> {
        let (mut auth, from_source) = {
            let cfg = self.config.lock().unwrap();
            match (&cfg.source, &cfg.romm) {
                (Some(LibrarySource::Romm(a)), _) => (a.clone(), true),
                (_, Some(a)) => (a.clone(), false),
                _ => return Err("RomM is not set up".into()),
            }
        };
        if auth.refresh_token.is_empty() {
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
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.id == rom_id)
            .cloned()
            .ok_or_else(|| format!("unknown game {id}"))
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
        self.config.lock().unwrap().source.as_ref().map(Source::from_config)
    }

    fn require_source(&self) -> Result<Source, String> {
        self.source().ok_or_else(|| "No games are set up yet".to_string())
    }

    /// Looks a game up by id, from RomM or the local folder.
    pub async fn game_file(&self, id: &str) -> Result<GameFile, String> {
        self.require_source()?.game_file(self, id).await
    }

    /// Drops the RomM game list, in memory and on disk, e.g. when the server changes.
    pub(crate) fn forget_roms(&self) {
        self.roms.lock().unwrap().clear();
        let _ = std::fs::remove_file(self.roms_file());
    }

    pub(crate) fn covers_dir(&self) -> PathBuf {
        self.cache_dir.join("covers")
    }
}

// ---------- RomM tokens ----------

/// Secret store keys: RomM as the game source, and RomM for saves only (games from a folder).
const ROMM_SOURCE_SECRET: &str = "romm";
const ROMM_SAVES_SECRET: &str = "romm-saves";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
struct RommTokens {
    access_token: String,
    refresh_token: String,
}

/// Every RomM sign-in in `cfg`, with its secret store key.
fn romm_slots(cfg: &mut AppConfig) -> [(&'static str, Option<&mut RommAuth>); 2] {
    let source = match &mut cfg.source {
        Some(LibrarySource::Romm(a)) => Some(a),
        _ => None,
    };
    [(ROMM_SOURCE_SECRET, source), (ROMM_SAVES_SECRET, cfg.romm.as_mut())]
}

/// The tokens of each RomM sign-in in `cfg`, by secret store key.
fn romm_tokens(cfg: &mut AppConfig) -> [(&'static str, Option<RommTokens>); 2] {
    romm_slots(cfg).map(|(key, auth)| {
        let tokens = auth.filter(|a| !a.refresh_token.is_empty()).map(|a| RommTokens {
            access_token: a.access_token.clone(),
            refresh_token: a.refresh_token.clone(),
        });
        (key, tokens)
    })
}

/// Fills in RomM tokens from the secret store. A config.json written by an older version
/// still holds them; those are moved into the store first. Returns true when config.json
/// should be rewritten so the old copy is gone.
fn attach_romm_tokens(cfg: &mut AppConfig, store: &dyn SecretStore) -> bool {
    let mut migrated = false;
    for (key, auth) in romm_slots(cfg) {
        let Some(auth) = auth else { continue };
        if !auth.refresh_token.is_empty() {
            let tokens = RommTokens { access_token: auth.access_token.clone(), refresh_token: auth.refresh_token.clone() };
            migrated |= secrets::set_json(store, key, &tokens).is_ok();
        } else if let Some(t) = secrets::get_json::<RommTokens>(store, key) {
            auth.access_token = t.access_token;
            auth.refresh_token = t.refresh_token;
        }
    }
    migrated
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

// ---------- Setup ----------

#[derive(Serialize)]
pub struct SetupState {
    /// `romm`, `local`, or null before setup.
    source: Option<&'static str>,
    romm_url: Option<String>,
    username: Option<String>,
    local_path: Option<String>,
    download_dir: String,
    /// `folder` or `romm`.
    save_target: SaveTarget,
    /// RomM address used for saves when games come from a folder.
    saves_romm_url: Option<String>,
    /// Folder picking is desktop-only for now.
    can_pick_folder: bool,
}

#[tauri::command]
pub fn setup_state(lib: State<'_, Library>) -> SetupState {
    let download_dir = lib.download_dir().to_string_lossy().into_owned();
    let cfg = lib.config.lock().unwrap();
    let (source, romm_url, username, local_path) = match &cfg.source {
        Some(LibrarySource::Romm(a)) => (Some("romm"), Some(a.url.clone()), Some(a.username.clone()), None),
        Some(LibrarySource::Local { path }) => (Some("local"), None, None, Some(path.to_string_lossy().into_owned())),
        None => (None, None, None, None),
    };
    SetupState {
        source,
        romm_url,
        username,
        local_path,
        download_dir,
        save_target: cfg.save_target,
        saves_romm_url: cfg.romm.as_ref().map(|a| a.url.clone()),
        can_pick_folder: cfg!(desktop),
    }
}

#[tauri::command]
pub async fn romm_probe(url: String) -> Result<romm::ServerInfo, String> {
    romm::probe(&url).await
}

#[tauri::command]
pub async fn romm_login(
    lib: State<'_, Library>,
    url: String,
    username: String,
    password: String,
) -> Result<(), String> {
    let url = romm::normalize_url(&url)?;
    let auth = romm::login(&url, username.trim(), &password).await?;
    lib.forget_roms();
    lib.update_config(|c| c.source = Some(LibrarySource::Romm(auth)))
}

/// Signs in to RomM for saves only, keeping games where they are.
#[tauri::command]
pub async fn romm_login_saves(lib: State<'_, Library>, url: String, username: String, password: String) -> Result<(), String> {
    let url = romm::normalize_url(&url)?;
    let auth = romm::login(&url, username.trim(), &password).await?;
    lib.update_config(|c| {
        c.romm = Some(auth);
        c.save_target = SaveTarget::Romm;
    })
}

#[tauri::command]
pub fn set_save_target(lib: State<'_, Library>, target: SaveTarget) -> Result<(), String> {
    lib.update_config(|c| c.save_target = target)
}

/// Signs in to the same RomM server and account again, e.g. so a sign-in from before
/// Romora asked to read firmware gets that permission. Both places a sign-in is kept
/// (games and saves) are refreshed when they are the same account.
#[tauri::command]
pub async fn romm_sign_in_again(lib: State<'_, Library>, password: String) -> Result<(), String> {
    let current = {
        let cfg = lib.config.lock().unwrap();
        match (&cfg.source, &cfg.romm) {
            (Some(LibrarySource::Romm(a)), _) => a.clone(),
            (_, Some(a)) => a.clone(),
            _ => return Err("RomM is not set up".into()),
        }
    };
    let auth = romm::login(&current.url, &current.username, &password).await?;
    let same = |a: &RommAuth| a.url == current.url && a.username == current.username;
    lib.update_config(|c| {
        if let Some(LibrarySource::Romm(a)) = &c.source {
            if same(a) {
                c.source = Some(LibrarySource::Romm(auth.clone()));
            }
        }
        if c.romm.as_ref().is_some_and(same) {
            c.romm = Some(auth.clone());
        }
    })
}

/// The RomM server and account Romora is signed in to, for a "sign in again" prompt.
#[derive(Serialize)]
pub struct RommAccount {
    url: String,
    username: String,
}

#[tauri::command]
pub fn romm_account(lib: State<'_, Library>) -> Option<RommAccount> {
    let cfg = lib.config.lock().unwrap();
    let a = match (&cfg.source, &cfg.romm) {
        (Some(LibrarySource::Romm(a)), _) => a,
        (_, Some(a)) => a,
        _ => return None,
    };
    Some(RommAccount { url: a.url.clone(), username: a.username.clone() })
}

/// Where BIOS, firmware and keys come from, and the folder they are kept in.
#[derive(Serialize)]
pub struct BiosSetup {
    source: BiosSource,
    folder: String,
    /// RomM is signed in, so `romm` can be chosen.
    romm_available: bool,
}

#[tauri::command]
pub fn bios_setup(lib: State<'_, Library>) -> BiosSetup {
    let cfg = lib.config.lock().unwrap();
    let romm_available = matches!(cfg.source, Some(LibrarySource::Romm(_))) || cfg.romm.is_some();
    let source = cfg.bios_source;
    drop(cfg);
    BiosSetup { source, folder: lib.folder(Place::Bios).to_string_lossy().into_owned(), romm_available }
}

/// `folder`: only the BIOS folder. `romm`: also fetch missing files from RomM's firmware.
#[tauri::command]
pub fn set_bios_source(lib: State<'_, Library>, source: BiosSource) -> Result<(), String> {
    lib.update_config(|c| c.bios_source = source)
}

impl Library {
    /// The BIOS folder for one console.
    pub fn bios_dir(&self, system: &str) -> PathBuf {
        self.folder(Place::Bios).join(sanitize(system))
    }

    pub fn bios_source(&self) -> BiosSource {
        self.config.lock().unwrap().bios_source
    }
}

#[derive(Serialize)]
pub struct FolderScan {
    platforms: usize,
    games: usize,
}

#[tauri::command]
pub fn set_local_folder(lib: State<'_, Library>, path: String) -> Result<FolderScan, String> {
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(format!("{path} is not a folder"));
    }
    let games = crate::sources::folder::scan(&root);
    let platforms = games.iter().map(|g| &g.platform).collect::<std::collections::HashSet<_>>().len();
    let scan = FolderScan { platforms, games: games.len() };
    lib.update_config(|c| c.source = Some(LibrarySource::Local { path: root }))?;
    Ok(scan)
}

#[tauri::command]
pub fn reset_setup(lib: State<'_, Library>) -> Result<(), String> {
    lib.forget_roms();
    lib.update_config(|c| {
        c.source = None;
        c.romm = None;
        c.save_target = SaveTarget::default();
    })
}

// ---------- Games ----------

/// All games. RomM games come from the list saved last time straight away, so installed games
/// show and play without a connection; the server is then asked in the background and
/// `games-changed` tells the app when the list changed. Pass `refresh` to wait for the server.
#[tauri::command]
pub async fn list_games(
    app: AppHandle,
    lib: State<'_, Library>,
    launcher: State<'_, crate::launcher::Launcher>,
    refresh: bool,
) -> Result<Vec<Game>, String> {
    let Some(source) = lib.source() else { return Ok(Vec::new()) };
    let from_saved = matches!(source, Source::Romm(_)) && !refresh && !lib.has_roms() && lib.saved_roms().is_some();
    let mut games = source.games(&lib, refresh).await?;
    // Play on this device counts too: local folders, offline play, or RomM not told yet.
    for g in &mut games {
        g.last_played = g.last_played.max(launcher.records.get(&g.id).last_played);
    }
    if from_saved {
        tauri::async_runtime::spawn(async move {
            let lib = app.state::<Library>();
            let before = lib.roms.lock().unwrap().iter().map(|r| r.id).collect::<Vec<_>>();
            if let Ok(now) = lib.fetch_roms().await {
                if now.iter().map(|r| r.id).collect::<Vec<_>>() != before {
                    let _ = app.emit("games-changed", ());
                }
            }
        });
    }
    Ok(games)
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

/// Copies a game's cover into the cache (from RomM, or for folder games from the folder or
/// libretro-thumbnails when that is on) and returns its file path.
#[tauri::command]
pub async fn game_cover(lib: State<'_, Library>, id: String) -> Result<Option<String>, String> {
    let file = lib.require_source()?.cover(&lib, &id).await?;
    Ok(file.map(|f| f.to_string_lossy().into_owned()))
}

/// Description, rating, play time and latest save for a game's info panel.
#[tauri::command]
pub async fn game_details(
    lib: State<'_, Library>,
    launcher: State<'_, crate::launcher::Launcher>,
    id: String,
) -> Result<romm::Details, String> {
    let mut details = match lib.require_source()?.details(&lib, &id).await {
        Ok(d) => {
            lib.save_details(&id, &d);
            d
        }
        // Offline or the server is down: what was fetched last time is better than nothing.
        Err(e) => lib.cached_details(&id).ok_or(e)?,
    };
    // Play time on this device, which also covers local folders and offline play.
    launcher.records.get(&id).merge_into(&mut details);
    Ok(details)
}

/// What the info panel showed last time, read from disk so it opens at once; `game_details`
/// then refreshes it.
#[tauri::command]
pub fn cached_game_details(
    lib: State<'_, Library>,
    launcher: State<'_, crate::launcher::Launcher>,
    id: String,
) -> Option<romm::Details> {
    let mut details = lib.cached_details(&id)?;
    launcher.records.get(&id).merge_into(&mut details);
    Some(details)
}

/// A file name for a game id such as `romm:123`.
fn cache_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

impl Library {
    fn details_path(&self, id: &str) -> PathBuf {
        self.cache_dir.join("details").join(format!("{}.json", cache_name(id)))
    }

    pub(crate) fn cached_details(&self, id: &str) -> Option<romm::Details> {
        serde_json::from_slice(&std::fs::read(self.details_path(id)).ok()?).ok()
    }

    /// Best effort: a cache that can't be written only costs a slower panel next time.
    pub(crate) fn save_details(&self, id: &str, details: &romm::Details) {
        let path = self.details_path(id);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(bytes) = serde_json::to_vec(details) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

#[cfg(test)]
mod details_cache_tests {
    use super::{cache_name, save_json};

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
    fn ids_become_safe_file_names() {
        assert_eq!(cache_name("romm:123"), "romm_123");
        assert_eq!(cache_name("folder:snes/Chrono Quest.sfc"), "folder_snes_Chrono_Quest_sfc");
    }
}

/// Whether folder games look up box art online.
#[tauri::command]
pub fn folder_artwork(lib: State<'_, Library>) -> bool {
    lib.settings().folder_artwork
}

#[tauri::command]
pub fn set_folder_artwork(lib: State<'_, Library>, on: bool) -> Result<(), String> {
    lib.update_config(|c| c.settings.folder_artwork = on)
}

/// How games open on a computer: fullscreen, borderless or windowed.
#[tauri::command]
pub fn window_mode(lib: State<'_, Library>) -> crate::settings::WindowMode {
    lib.settings().window_mode
}

#[tauri::command]
pub fn set_window_mode(lib: State<'_, Library>, mode: crate::settings::WindowMode) -> Result<(), String> {
    lib.update_config(|c| c.settings.window_mode = mode)
}

#[derive(Serialize)]
pub struct SaveEntry {
    game_id: String,
    game: String,
    platform: String,
    file_name: String,
    emulator: Option<String>,
    size: u64,
    updated_at: String,
}

/// Every save on RomM for this account, newest first.
#[tauri::command]
pub async fn list_saves(lib: State<'_, Library>) -> Result<Vec<SaveEntry>, String> {
    if !matches!(lib.config.lock().unwrap().source, Some(LibrarySource::Romm(_))) {
        return Ok(Vec::new());
    }
    let auth = lib.romm_auth().await?;
    let saves: Vec<serde_json::Value> = romm::get(&auth, "/api/saves")
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    if lib.roms.lock().unwrap().is_empty() {
        let roms = romm::list_roms(&auth).await?;
        *lib.roms.lock().unwrap() = roms;
    }
    let roms = lib.roms.lock().unwrap().clone();
    let mut out: Vec<SaveEntry> = saves
        .iter()
        .filter_map(|s| {
            let rom_id = s.get("rom_id")?.as_i64()?;
            let rom = roms.iter().find(|r| r.id == rom_id);
            Some(SaveEntry {
                game_id: format!("romm:{rom_id}"),
                game: rom
                    .and_then(|r| r.name.clone())
                    .unwrap_or_else(|| format!("Game {rom_id}")),
                platform: rom
                    .and_then(|r| r.platform_display_name.clone())
                    .unwrap_or_default(),
                file_name: s.get("file_name")?.as_str()?.to_string(),
                emulator: s.get("emulator").and_then(|v| v.as_str()).map(str::to_string),
                size: s.get("file_size_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
                updated_at: s.get("updated_at")?.as_str()?.to_string(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

#[derive(Serialize)]
pub struct Storage {
    /// Downloaded ROMs.
    roms: u64,
    /// Installed recomps and emulators.
    apps: u64,
    /// Cached artwork.
    covers: u64,
    /// Space left and total size of the drive holding the downloads, when known.
    free: Option<u64>,
    total: Option<u64>,
}

pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// How much space Romora uses on this device, by kind.
#[tauri::command]
pub async fn storage_usage(lib: State<'_, Library>) -> Result<Storage, String> {
    let roms_dir = lib.download_dir();
    let app_dirs = [lib.folder(Place::Emulators), lib.folder(Place::Recomps), lib.legacy_apps_dir()];
    let covers_dir = lib.cache_dir.join("covers");
    tauri::async_runtime::spawn_blocking(move || {
        let probe = if roms_dir.exists() { roms_dir.clone() } else { roms_dir.ancestors().find(|p| p.exists()).map(Path::to_path_buf).unwrap_or_default() };
        Storage {
            roms: dir_size(&roms_dir),
            apps: app_dirs.iter().map(|d| dir_size(d)).sum(),
            covers: dir_size(&covers_dir),
            free: fs2::available_space(&probe).ok(),
            total: fs2::total_space(&probe).ok(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Removes the downloaded copy of a RomM game from this device. The game stays on RomM.
#[tauri::command]
pub fn delete_local(lib: State<'_, Library>, id: String) -> Result<(), String> {
    let rom = lib.rom(&id)?;
    let path = lib.rom_local_path(&rom);
    if path.is_file() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn romm_config(access: &str, refresh: &str) -> AppConfig {
        AppConfig {
            source: Some(LibrarySource::Romm(RommAuth {
                url: "https://romm".into(),
                username: "pau".into(),
                access_token: access.into(),
                refresh_token: refresh.into(),
                access_expires_at: 0,
            })),
            ..Default::default()
        }
    }

    #[test]
    fn old_config_tokens_move_to_the_secret_store() {
        let store = crate::secrets::MemoryStore::default();
        let mut cfg = romm_config("a", "r");
        assert!(attach_romm_tokens(&mut cfg, &store), "config.json must be rewritten");
        let saved: RommTokens = secrets::get_json(&store, ROMM_SOURCE_SECRET).unwrap();
        assert_eq!((saved.access_token.as_str(), saved.refresh_token.as_str()), ("a", "r"));

        // Next start: config.json has no tokens; they come back from the store.
        let mut cfg = romm_config("", "");
        assert!(!attach_romm_tokens(&mut cfg, &store));
        assert!(matches!(cfg.source, Some(LibrarySource::Romm(ref a)) if a.refresh_token == "r"));
    }

    #[test]
    fn saves_only_sign_in_has_its_own_secret() {
        let store = crate::secrets::MemoryStore::default();
        let mut cfg = AppConfig {
            source: Some(LibrarySource::Local { path: "/games".into() }),
            romm: match romm_config("a2", "r2").source {
                Some(LibrarySource::Romm(a)) => Some(a),
                _ => None,
            },
            ..Default::default()
        };
        assert!(attach_romm_tokens(&mut cfg, &store));
        assert!(secrets::get_json::<RommTokens>(&store, ROMM_SOURCE_SECRET).is_none());
        let t = romm_tokens(&mut cfg);
        assert_eq!(t[0].1, None);
        assert_eq!(t[1].1.as_ref().map(|t| t.refresh_token.as_str()), Some("r2"));
        cfg.romm = None;
        assert_eq!(romm_tokens(&mut cfg)[1].1, None, "signing out clears the saves secret");
    }

    #[test]
    fn sanitize_blocks_traversal() {
        assert_eq!(sanitize("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(sanitize(".."), "_");
        assert_eq!(sanitize("Mario (USA).z64"), "Mario (USA).z64");
    }
}
