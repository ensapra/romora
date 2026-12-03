//! The player's library: setup, listing games, covers, downloads and local copies.
//! Everything the UI calls lives here as Tauri commands.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::AsyncWriteExt;

use crate::config::{AppConfig, LibrarySource, RommAuth};
use crate::romm::{self, Rom};
use crate::secrets::{self, SecretStore};
use crate::storage::Place;

pub struct Library {
    config_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    config: Mutex<AppConfig>,
    secrets: Arc<dyn SecretStore>,
    roms: Mutex<Vec<Rom>>,
    downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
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
            downloads: Mutex::new(HashMap::new()),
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

    pub fn downloading(&self) -> bool {
        !self.downloads.lock().unwrap().is_empty()
    }

    fn download_dir(&self) -> PathBuf {
        self.folder(Place::Roms)
    }

    pub(crate) fn settings(&self) -> crate::settings::Settings {
        self.config.lock().unwrap().settings.clone()
    }

    pub(crate) fn is_romm(&self) -> bool {
        matches!(self.config.lock().unwrap().source, Some(LibrarySource::Romm(_)))
    }

    /// RomM games known so far, fetching the list once if it is not loaded yet.
    pub(crate) async fn roms(&self) -> Result<Vec<Rom>, String> {
        if self.roms.lock().unwrap().is_empty() {
            let auth = self.romm_auth().await?;
            let roms = romm::list_roms(&auth).await?;
            *self.roms.lock().unwrap() = roms;
        }
        Ok(self.roms.lock().unwrap().clone())
    }

    pub(crate) fn update_config(&self, f: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
        let mut cfg = self.config.lock().unwrap();
        f(&mut cfg);
        cfg.save(&self.config_dir)
    }

    /// Makes `auth` the library source, with its tokens in the secret store.
    fn set_romm(&self, auth: RommAuth) -> Result<(), String> {
        secrets::set_json(&*self.secrets, ROMM_SECRET, &RommTokens::from(&auth))?;
        self.update_config(|c| c.source = Some(LibrarySource::Romm(auth)))
    }

    /// Replaces the library source with something that is not RomM, forgetting its tokens.
    fn set_non_romm(&self, source: Option<LibrarySource>) -> Result<(), String> {
        self.roms.lock().unwrap().clear();
        self.update_config(|c| c.source = source)?;
        self.secrets.delete(ROMM_SECRET)
    }

    /// A RomM sign-in with a fresh access token, persisted if it was refreshed.
    pub(crate) async fn romm_auth(&self) -> Result<RommAuth, String> {
        let mut auth = match &self.config.lock().unwrap().source {
            Some(LibrarySource::Romm(a)) => a.clone(),
            _ => return Err("RomM is not set up".into()),
        };
        if auth.refresh_token.is_empty() {
            return Err("Your RomM sign-in is missing. Sign in again from Settings.".into());
        }
        if romm::ensure_fresh(&mut auth).await? {
            self.set_romm(auth.clone())?;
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

    fn rom_local_path(&self, rom: &Rom) -> PathBuf {
        let mut name = sanitize(&rom.fs_name);
        if rom.has_multiple_files && !name.to_lowercase().ends_with(".zip") {
            name.push_str(".zip");
        }
        self.download_dir().join(sanitize(&rom.platform_slug)).join(name)
    }
}

const ROMM_SECRET: &str = "romm";

#[derive(Serialize, serde::Deserialize)]
struct RommTokens {
    access_token: String,
    refresh_token: String,
}

impl From<&RommAuth> for RommTokens {
    fn from(a: &RommAuth) -> Self {
        Self { access_token: a.access_token.clone(), refresh_token: a.refresh_token.clone() }
    }
}

/// Fills in the RomM tokens from the secret store. A config.json written by an older version
/// still holds them; those are moved into the store first. Returns true when config.json
/// should be rewritten so the old copy is gone.
fn attach_romm_tokens(cfg: &mut AppConfig, store: &dyn SecretStore) -> bool {
    let Some(LibrarySource::Romm(auth)) = &mut cfg.source else { return false };
    if !auth.refresh_token.is_empty() {
        return secrets::set_json(store, ROMM_SECRET, &RommTokens::from(&*auth)).is_ok();
    }
    if let Some(t) = secrets::get_json::<RommTokens>(store, ROMM_SECRET) {
        auth.access_token = t.access_token;
        auth.refresh_token = t.refresh_token;
    }
    false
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
    SetupState { source, romm_url, username, local_path, download_dir, can_pick_folder: cfg!(desktop) }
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
    lib.roms.lock().unwrap().clear();
    lib.set_romm(auth)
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
    let games = scan_local(&root);
    let platforms = games.iter().map(|g| &g.platform).collect::<std::collections::HashSet<_>>().len();
    let scan = FolderScan { platforms, games: games.len() };
    lib.set_non_romm(Some(LibrarySource::Local { path: root }))?;
    Ok(scan)
}

#[tauri::command]
pub fn reset_setup(lib: State<'_, Library>) -> Result<(), String> {
    lib.set_non_romm(None)
}

// ---------- Games ----------

#[derive(Debug, Clone, Serialize)]
pub struct Game {
    id: String,
    name: String,
    platform: String,
    platform_name: String,
    size: u64,
    /// Cached cover on disk, if already fetched. Otherwise call `game_cover`.
    cover: Option<String>,
    has_cover: bool,
    downloaded: bool,
    /// Can be removed from this device (RomM downloads only, never the player's own folder).
    deletable: bool,
}

const ROM_EXTENSIONS_SKIP: &[&str] = &["txt", "nfo", "jpg", "jpeg", "png", "xml", "dat", "db", "ini", "srm", "sav", "state"];

/// A local library is `<root>/<platform>/<game file or folder>`.
fn scan_local(root: &Path) -> Vec<Game> {
    let mut games = Vec::new();
    let Ok(platforms) = std::fs::read_dir(root) else { return games };
    for p in platforms.flatten().filter(|e| e.path().is_dir()) {
        let platform = p.file_name().to_string_lossy().into_owned();
        let Ok(entries) = std::fs::read_dir(p.path()) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            let ext = path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if path.is_file() && ROM_EXTENSIONS_SKIP.contains(&ext.as_str()) {
                continue;
            }
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            games.push(Game {
                id: format!("local:{platform}/{}", e.file_name().to_string_lossy()),
                name,
                platform: platform.clone(),
                platform_name: platform.clone(),
                size,
                cover: None,
                has_cover: false,
                downloaded: true,
                deletable: false,
            });
        }
    }
    games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    games
}

fn cover_file(lib: &Library, rom_id: i64) -> PathBuf {
    lib.cache_dir.join("covers").join(format!("{rom_id}.img"))
}

fn rom_to_game(lib: &Library, rom: &Rom) -> Game {
    let cover = cover_file(lib, rom.id);
    Game {
        id: format!("romm:{}", rom.id),
        name: rom.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| rom.fs_name.clone()),
        platform: rom.platform_slug.clone(),
        platform_name: rom.platform_display_name.clone().unwrap_or_else(|| rom.platform_slug.clone()),
        size: rom.fs_size_bytes,
        cover: cover.is_file().then(|| cover.to_string_lossy().into_owned()),
        has_cover: rom.path_cover_small.as_deref().is_some_and(|p| !p.is_empty()),
        downloaded: lib.rom_local_path(rom).is_file(),
        deletable: true,
    }
}

/// All games. RomM results are cached in memory; pass `refresh` to ask the server again.
#[tauri::command]
pub async fn list_games(lib: State<'_, Library>, refresh: bool) -> Result<Vec<Game>, String> {
    let source = lib.config.lock().unwrap().source.clone();
    match source {
        None => Ok(Vec::new()),
        Some(LibrarySource::Local { path }) => Ok(scan_local(&path)),
        Some(LibrarySource::Romm(_)) => {
            if refresh || lib.roms.lock().unwrap().is_empty() {
                let auth = lib.romm_auth().await?;
                let roms = romm::list_roms(&auth).await?;
                *lib.roms.lock().unwrap() = roms;
            }
            let roms = lib.roms.lock().unwrap().clone();
            Ok(roms.iter().map(|r| rom_to_game(&lib, r)).collect())
        }
    }
}

/// Fetches a game's cover from RomM into the cache and returns its file path.
#[tauri::command]
pub async fn game_cover(lib: State<'_, Library>, id: String) -> Result<Option<String>, String> {
    let rom = lib.rom(&id)?;
    let file = cover_file(&lib, rom.id);
    if file.is_file() {
        return Ok(Some(file.to_string_lossy().into_owned()));
    }
    let Some(path) = rom.path_cover_large.or(rom.path_cover_small).filter(|p| !p.is_empty()) else {
        return Ok(None);
    };
    let auth = lib.romm_auth().await?;
    let bytes = romm::get(&auth, &path).await?.bytes().await.map_err(|e| e.to_string())?;
    tokio::fs::create_dir_all(file.parent().unwrap()).await.map_err(|e| e.to_string())?;
    tokio::fs::write(&file, &bytes).await.map_err(|e| e.to_string())?;
    Ok(Some(file.to_string_lossy().into_owned()))
}

/// Description, rating, play time and latest save for a game's info panel.
#[tauri::command]
pub async fn game_details(lib: State<'_, Library>, id: String) -> Result<romm::Details, String> {
    if id.starts_with("local:") {
        return Ok(romm::Details::default());
    }
    let rom = lib.rom(&id)?;
    let auth = lib.romm_auth().await?;
    romm::details(&auth, rom.id).await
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

// ---------- Downloads ----------

#[derive(Clone, Serialize)]
struct Progress {
    id: String,
    received: u64,
    total: u64,
}

#[derive(Clone, Serialize)]
struct Finished {
    id: String,
    /// Null on success.
    error: Option<String>,
    cancelled: bool,
}

/// Starts downloading a game in the background. Progress arrives as `download-progress`
/// events and the end as one `download-finished` event.
#[tauri::command]
pub async fn download_game(app: AppHandle, lib: State<'_, Library>, id: String) -> Result<(), String> {
    let rom = lib.rom(&id)?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut active = lib.downloads.lock().unwrap();
        if active.contains_key(&id) {
            return Ok(());
        }
        active.insert(id.clone(), cancel.clone());
    }
    let auth = match lib.romm_auth().await {
        Ok(a) => a,
        Err(e) => {
            lib.downloads.lock().unwrap().remove(&id);
            return Err(e);
        }
    };
    let target = lib.rom_local_path(&rom);
    tauri::async_runtime::spawn(async move {
        let result = fetch_to_file(&app, &auth, &rom, &id, &target, &cancel).await;
        let lib = app.state::<Library>();
        lib.downloads.lock().unwrap().remove(&id);
        let cancelled = cancel.load(Ordering::Relaxed);
        let error = match result {
            Err(e) if !cancelled => Some(e),
            _ => None,
        };
        let _ = app.emit("download-finished", Finished { id, error, cancelled });
    });
    Ok(())
}

async fn fetch_to_file(
    app: &AppHandle,
    auth: &RommAuth,
    rom: &Rom,
    id: &str,
    target: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let response = romm::get(auth, &romm::content_path(rom)).await?;
    let total = response.content_length().unwrap_or(rom.fs_size_bytes);
    let dir = target.parent().ok_or("bad target path")?;
    tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    let part = target.with_extension("part");
    let mut file = tokio::fs::File::create(&part).await.map_err(|e| e.to_string())?;

    let mut stream = response.bytes_stream();
    let mut received: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let outcome: Result<(), String> = async {
        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let chunk = chunk.map_err(|e| format!("Download interrupted: {e}"))?;
            file.write_all(&chunk).await.map_err(|e| e.to_string())?;
            received += chunk.len() as u64;
            if last_emit.elapsed() >= Duration::from_millis(200) {
                last_emit = Instant::now();
                let _ = app.emit("download-progress", Progress { id: id.to_string(), received, total });
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        Ok(())
    }
    .await;
    drop(file);
    match outcome {
        Ok(()) => {
            tokio::fs::rename(&part, target).await.map_err(|e| e.to_string())?;
            let _ = app.emit("download-progress", Progress { id: id.to_string(), received, total: received });
            Ok(())
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&part).await;
            Err(e)
        }
    }
}

#[tauri::command]
pub fn cancel_download(lib: State<'_, Library>, id: String) {
    if let Some(flag) = lib.downloads.lock().unwrap().get(&id) {
        flag.store(true, Ordering::Relaxed);
    }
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
        let saved: RommTokens = secrets::get_json(&store, ROMM_SECRET).unwrap();
        assert_eq!((saved.access_token.as_str(), saved.refresh_token.as_str()), ("a", "r"));

        // Next start: config.json has no tokens; they come back from the store.
        let mut cfg = romm_config("", "");
        assert!(!attach_romm_tokens(&mut cfg, &store));
        assert!(matches!(cfg.source, Some(LibrarySource::Romm(ref a)) if a.refresh_token == "r"));
    }

    #[test]
    fn sanitize_blocks_traversal() {
        assert_eq!(sanitize("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(sanitize(".."), "_");
        assert_eq!(sanitize("Mario (USA).z64"), "Mario (USA).z64");
    }

    #[test]
    fn scans_platform_folders() {
        let root = std::env::temp_dir().join(format!("romora-scan-{}", std::process::id()));
        std::fs::create_dir_all(root.join("snes")).unwrap();
        std::fs::write(root.join("snes/Chrono Trigger.sfc"), b"x").unwrap();
        std::fs::write(root.join("snes/readme.txt"), b"x").unwrap();
        let games = scan_local(&root);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].name, "Chrono Trigger");
        assert_eq!(games[0].platform, "snes");
        std::fs::remove_dir_all(root).ok();
    }
}
