//! Setup: choosing RomM or a folder, signing in, the BIOS source and preferences.

use std::path::PathBuf;

use serde::Serialize;
use tauri::State;

use super::{sanitize, Library};
use crate::config::{AppConfig, BiosSource, LibrarySource, RommAuth, SaveTarget, SourceConfig};
use crate::romm;
use crate::storage::Place;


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
    /// Save sync with RomM needs the first source to be RomM, or a saves-only sign-in.
    /// Games from added sources keep their saves on this device.
    saves_sync_supported: bool,
    saves_sync_disabled_reason: Option<String>,
    /// Folder picking: desktop paths, or the system folder picker on Android.
    can_pick_folder: bool,
}

#[tauri::command]
pub fn setup_state(lib: State<'_, Library>) -> SetupState {
    let download_dir = lib.download_dir().to_string_lossy().into_owned();
    let cfg = lib.config.lock().unwrap();
    let (source, romm_url, username, local_path) = match &cfg.source {
        Some(LibrarySource::Romm(a)) => (Some("romm"), Some(a.url.clone()), Some(a.username.clone()), None),
        Some(LibrarySource::Local { path }) => (Some("local"), None, None, Some(path.to_string_lossy().into_owned())),
        Some(LibrarySource::SafFolder { uri, .. }) => (Some("local"), None, None, Some(saf_tree_location(uri))),
        None => (None, None, None, None),
    };
    let saves_sync_supported = matches!(cfg.source, Some(LibrarySource::Romm(_))) || cfg.romm.is_some();
    SetupState {
        saves_sync_supported,
        saves_sync_disabled_reason: (!saves_sync_supported)
            .then(|| "Save sync needs a RomM server as your first source, or a RomM sign-in for saves.".to_string()),
        source,
        romm_url,
        username,
        local_path,
        download_dir,
        save_target: cfg.save_target,
        saves_romm_url: cfg.romm.as_ref().map(|a| a.url.clone()),
        can_pick_folder: true,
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
    let added: Vec<String> = lib.config.lock().unwrap().sources.iter().map(|s| s.id.clone()).collect();
    for id in &added {
        lib.forget_source_roms(id);
    }
    lib.update_config(|c| {
        c.source = None;
        c.sources.clear();
        c.romm = None;
        c.save_target = SaveTarget::default();
    })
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


// ---------- Sources ----------

/// A readable place for an Android folder: `Internal storage / Roms / SNES`.
fn saf_tree_location(uri: &str) -> String {
    fn decode(value: &str) -> String {
        let bytes = value.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'%' && index + 2 < bytes.len() {
                if let Some(byte) = std::str::from_utf8(&bytes[index + 1..index + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    out.push(byte);
                    index += 3;
                    continue;
                }
            }
            out.push(bytes[index]);
            index += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    let Some(encoded_id) = uri.split("/tree/").nth(1).and_then(|part| part.split('/').next()) else {
        return uri.to_string();
    };
    let document_id = decode(encoded_id);
    let (volume, path) = document_id.split_once(':').unwrap_or(("storage", &document_id));
    let volume_name = if volume.eq_ignore_ascii_case("primary") { "Internal storage".to_string() } else { format!("SD card {volume}") };
    let path = path.trim_matches('/').replace('/', " / ");
    if path.is_empty() { volume_name } else { format!("{volume_name} / {path}") }
}

/// One source as Settings and Welcome list it. Sign-in tokens are never included.
#[derive(Serialize)]
pub struct SourceInfo {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub path: Option<String>,
    pub url: Option<String>,
    pub connected: bool,
    pub error: Option<String>,
}

fn new_source_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let tick = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("src-{:x}-{:x}", tick, NEXT.fetch_add(1, Ordering::Relaxed))
}

fn source_info(source: &SourceConfig, connected: bool, error: Option<String>) -> SourceInfo {
    let (kind, path, url) = match &source.source {
        LibrarySource::Local { path } => ("folder", Some(path.to_string_lossy().into_owned()), None),
        LibrarySource::Romm(auth) => ("romm", None, Some(auth.url.clone())),
        LibrarySource::SafFolder { uri, .. } => ("folder", Some(saf_tree_location(uri)), None),
    };
    SourceInfo { id: source.id.clone(), name: source.name.clone(), kind, path, url, connected, error }
}

#[tauri::command]
pub fn list_source_types() -> Vec<crate::sources::registry::SourceTypeInfo> {
    crate::sources::registry::source_types()
}

/// Every source with whether it can be reached now.
#[tauri::command]
pub async fn list_sources(lib: State<'_, Library>) -> Result<Vec<SourceInfo>, String> {
    let sources = lib.config.lock().unwrap().all_sources();
    let mut result = Vec::new();
    for source in sources {
        let (connected, error) = match &source.source {
            LibrarySource::Local { path } => (path.is_dir(), (!path.is_dir()).then(|| format!("Folder not found: {}", path.display()))),
            LibrarySource::SafFolder { uri, .. } => {
                #[cfg(target_os = "android")]
                {
                    match crate::android_storage::tree_status(&lib.app_handle, uri).await {
                        Ok(status) => (status.available, status.message),
                        Err(e) => (false, Some(e)),
                    }
                }
                #[cfg(not(target_os = "android"))]
                {
                    let _ = uri;
                    (false, Some("Android folders can only be opened on Android".to_string()))
                }
            }
            LibrarySource::Romm(_) => match lib.romm_auth_for_source(&source.id).await {
                Ok(auth) => match romm::auth_probe(&auth).await {
                    Ok(()) => (true, None),
                    Err(e) => (false, Some(e)),
                },
                Err(e) => (false, Some(e)),
            },
        };
        result.push(source_info(&source, connected, error));
    }
    Ok(result)
}

fn source_name(name: Option<String>, fallback: String) -> String {
    let name = name.unwrap_or_default();
    let name = name.trim();
    if name.is_empty() { fallback } else { name.to_string() }
}

/// Adds a source. With none set up yet it becomes the first source (plain game ids, used
/// for save sync); otherwise it is added next to the others.
fn add_source_config(lib: &Library, source: LibrarySource, name: String) -> Result<SourceInfo, String> {
    let first = lib.config.lock().unwrap().source.is_none() && lib.config.lock().unwrap().sources.is_empty();
    if first {
        lib.forget_roms();
        lib.update_config(|c| c.source = Some(source))?;
        let entry = lib.source_config(AppConfig::PRIMARY).ok_or("source was not saved")?;
        return Ok(source_info(&entry, true, None));
    }
    let entry = SourceConfig { id: new_source_id(), name, source, legacy_ids: false };
    let info = source_info(&entry, true, None);
    lib.update_config(|cfg| cfg.sources.push(entry))?;
    Ok(info)
}

/// The folder Add ROMs copies into, added as a source the first time it is used.
pub(crate) fn register_imported_folder_source(lib: &Library, root: PathBuf, name: Option<String>) -> Result<SourceInfo, String> {
    std::fs::create_dir_all(&root).map_err(|e| format!("Could not create the imported games folder: {e}"))?;
    let existing = lib
        .config
        .lock()
        .unwrap()
        .all_sources()
        .into_iter()
        .find(|entry| matches!(&entry.source, LibrarySource::Local { path } if path == &root));
    if let Some(existing) = existing {
        return Ok(source_info(&existing, true, None));
    }
    add_source_config(lib, LibrarySource::Local { path: root }, source_name(name, "Imported games".into()))
}

#[tauri::command]
pub fn add_folder_source(lib: State<'_, Library>, path: String, name: Option<String>) -> Result<SourceInfo, String> {
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(format!("{path} is not a folder"));
    }
    let fallback = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Games folder".into());
    add_source_config(&lib, LibrarySource::Local { path: root }, source_name(name, fallback))
}

#[tauri::command]
pub async fn add_romm_source(
    lib: State<'_, Library>,
    name: Option<String>,
    url: String,
    username: String,
    password: String,
) -> Result<SourceInfo, String> {
    let url = romm::normalize_url(&url)?;
    let auth = romm::login(&url, username.trim(), &password).await?;
    let fallback = reqwest::Url::parse(&url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| url.clone());
    add_source_config(&lib, LibrarySource::Romm(auth), source_name(name, fallback))
}

/// Adds a source of a registered type from the form values the UI collected.
#[tauri::command]
pub async fn add_source(
    lib: State<'_, Library>,
    type_id: String,
    values: std::collections::HashMap<String, serde_json::Value>,
) -> Result<SourceInfo, String> {
    if !crate::sources::registry::contains(&type_id) {
        return Err(format!("Unknown source type {type_id}"));
    }
    let text = |key: &str| values.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
    let name = Some(text("name"));
    match type_id.as_str() {
        "folder" => {
            let selection = values.get("path").ok_or("Choose a folder")?;
            if let Some(path) = selection.as_str() {
                return add_folder_source(lib, path.to_string(), name);
            }
            if selection.get("kind").and_then(serde_json::Value::as_str) == Some("saf-tree") {
                #[cfg(target_os = "android")]
                {
                    let uri = selection.get("uri").and_then(serde_json::Value::as_str).ok_or("Folder access is missing")?;
                    let label = selection.get("label").and_then(serde_json::Value::as_str).unwrap_or("Games folder").to_string();
                    let status = crate::android_storage::tree_status(&lib.app_handle, uri).await?;
                    if !status.available {
                        return Err(status.message.unwrap_or_else(|| "The selected storage folder is unavailable".into()));
                    }
                    let source = LibrarySource::SafFolder { uri: uri.to_string(), label: label.clone() };
                    return add_source_config(&lib, source, source_name(name, label));
                }
                #[cfg(not(target_os = "android"))]
                return Err("Android folder selections only work on Android".into());
            }
            Err("Choose a valid folder".into())
        }
        "romm" => add_romm_source(lib, name, text("url"), text("username"), text("password")).await,
        _ => Err(format!("Source type {type_id} has no add handler")),
    }
}

/// Forgets a source. Its folder, downloads and saves are left untouched.
#[tauri::command]
pub fn remove_source(lib: State<'_, Library>, id: String) -> Result<(), String> {
    if lib.source_config(&id).is_none() {
        return Err(format!("unknown source {id}"));
    }
    lib.forget_source_roms(&id);
    lib.update_config(|cfg| {
        cfg.remove_source(&id);
    })
}

#[cfg(test)]
mod source_tests {
    use super::*;

    #[test]
    fn android_folders_show_a_readable_place() {
        assert_eq!(saf_tree_location("content://provider/tree/primary%3ARoms%2FSNES"), "Internal storage / Roms / SNES");
        assert_eq!(saf_tree_location("content://provider/tree/ABCD-1234%3ARoms"), "SD card ABCD-1234 / Roms");
        assert_eq!(saf_tree_location("content://provider/other"), "content://provider/other");
    }

    #[test]
    fn source_info_leaves_tokens_out() {
        let cfg = SourceConfig {
            id: "source-a".into(),
            name: "Main server".into(),
            legacy_ids: false,
            source: LibrarySource::Romm(RommAuth {
                url: "https://romm.example".into(),
                username: "player".into(),
                access_token: "secret-access".into(),
                refresh_token: "secret-refresh".into(),
                access_expires_at: 99,
            }),
        };
        let json = serde_json::to_string(&source_info(&cfg, true, None)).unwrap();
        assert!(json.contains("https://romm.example"));
        assert!(!json.contains("secret-"));
    }
}
