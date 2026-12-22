//! Setup: choosing RomM or a folder, signing in, the BIOS source and preferences.

use crate::locks::MutexExt;
use std::path::PathBuf;

use serde::Serialize;
use tauri::State;

use super::{sanitize, Library};
use crate::config::{AppConfig, LibrarySource, RommAuth, SaveTarget, SourceConfig};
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
    /// Whether the shared RomM connection is configured for additional uploads.
    saves_sync_supported: bool,
    saves_sync_disabled_reason: Option<String>,
    /// Folder picking: desktop paths, or the system folder picker on Android.
    can_pick_folder: bool,
}

#[tauri::command]
pub fn setup_state(lib: State<'_, Library>) -> SetupState {
    let download_dir = lib.download_dir().to_string_lossy().into_owned();
    let cfg = lib.config.locked();
    let (source, romm_url, username, local_path) = match &cfg.source {
        Some(LibrarySource::Romm(a)) => (Some("romm"), Some(a.url.clone()), Some(a.username.clone()), None),
        Some(LibrarySource::Local { path } | LibrarySource::Downloaded { path }) => (Some("local"), None, None, Some(path.to_string_lossy().into_owned())),
        Some(LibrarySource::SafFolder { uri, .. }) => (Some("local"), None, None, Some(crate::platform::storage::SafUri::parse(uri.clone()).map(|u| crate::platform::storage::display_tree(&u)).unwrap_or_else(|_| uri.clone()))),
        None => (None, None, None, None),
    };
    let saves_sync_supported = matches!(cfg.source, Some(LibrarySource::Romm(_))) || cfg.romm.is_some();
    SetupState {
        saves_sync_supported,
        saves_sync_disabled_reason: (!saves_sync_supported)
            .then(|| "Sign in to RomM in Settings to also upload local saves.".to_string()),
        source,
        romm_url,
        username,
        local_path,
        download_dir,
        save_target: cfg.save_target,
        saves_romm_url: cfg.romm.as_ref().map(|a| a.url.clone()),
        can_pick_folder: crate::platform::current().capabilities.library_folder_selection,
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
    lib.forget_roms();
    lib.update_config(|c| {
        if matches!(c.source, Some(LibrarySource::Romm(_))) {
            c.source = Some(LibrarySource::Romm(auth));
        } else {
            c.romm = Some(auth);
        }
    })
}

#[tauri::command]
pub fn set_save_target(lib: State<'_, Library>, target: SaveTarget) -> Result<(), String> {
    let _ = target; // Compatibility with older frontends; connection now controls uploads.
    lib.update_config(|c| c.save_target = SaveTarget::Folder)
}

/// Signs in to the same RomM server and account again, e.g. so a sign-in from before
/// Romora asked to read firmware gets that permission. Both places a sign-in is kept
/// (games and saves) are refreshed when they are the same account.
#[tauri::command]
pub async fn romm_sign_in_again(lib: State<'_, Library>, password: String) -> Result<(), String> {
    let current = {
        let cfg = lib.config.locked();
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
    let cfg = lib.config.locked();
    let a = match (&cfg.source, &cfg.romm) {
        (Some(LibrarySource::Romm(a)), _) => a,
        (_, Some(a)) => a,
        _ => return None,
    };
    Some(RommAccount { url: a.url.clone(), username: a.username.clone() })
}

/// What "Connect and verify" in Settings › RomM says.
#[derive(Serialize)]
pub struct RommCheck {
    ok: bool,
    message: String,
}

fn host_of(url: &str) -> &str {
    url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')
}

/// Restores or replaces a RomM library sign-in. A chosen local library uses the sign-in for
/// saves, BIOS and covers.
#[tauri::command]
pub async fn romm_connect(lib: State<'_, Library>, url: String, username: String, password: String) -> Result<RommCheck, String> {
    let url = romm::normalize_url(&url)?;
    let auth = romm::login(&url, username.trim(), &password).await?;
    {
        let _syncing = crate::saves::SYNC_LOCK.lock().await;
        let _refreshing = lib.romm_refresh.lock().await;
        let replace_catalog = {
            let cfg = lib.config.locked();
            match &cfg.source {
                Some(LibrarySource::Romm(a)) => a.url != auth.url || a.username != auth.username,
                Some(LibrarySource::Downloaded { .. }) => true,
                _ => cfg.romm.as_ref().is_some_and(|a| a.url != auth.url || a.username != auth.username),
            }
        };
        lib.update_config(|cfg| {
            if matches!(cfg.source, Some(LibrarySource::Romm(_) | LibrarySource::Downloaded { .. })) {
                cfg.source = Some(LibrarySource::Romm(auth));
            } else {
                cfg.romm = Some(auth);
            }
        })?;
        if replace_catalog {
            lib.forget_roms();
        }
    }
    romm_check(lib).await
}

/// Disconnects the account shown in Settings and makes primary downloads available locally.
#[tauri::command]
pub async fn romm_disconnect(lib: State<'_, Library>) -> Result<(), String> {
    let _syncing = crate::saves::SYNC_LOCK.lock().await;
    let _refreshing = lib.romm_refresh.lock().await;
    lib.update_config(|cfg| {
        let downloads = lib.configured_folder(cfg, Place::Roms);
        cfg.disconnect_romm(downloads);
    })?;
    lib.forget_roms();
    Ok(())
}

/// Connects to the RomM server Romora is signed in to and says how it went: its version and
/// the account, or what went wrong. Light enough to run every few minutes for the status dot:
/// the heartbeat, then one signed-in request for a single game, so "connected" means the
/// server answers *and* accepts the sign-in.
#[tauri::command]
pub async fn romm_check(lib: State<'_, Library>) -> Result<RommCheck, String> {
    let auth = match lib.romm_auth().await {
        Ok(a) => a,
        Err(e) => return Ok(RommCheck { ok: false, message: e }),
    };
    let server = match romm::probe(&auth.url).await {
        Ok(info) => romm::auth_probe(&auth).await.map(|()| info),
        Err(e) => Err(e),
    };
    Ok(match server {
        Ok(info) => RommCheck {
            ok: true,
            message: format!(
                "Connected to {}{}, signed in as {}",
                host_of(&auth.url),
                info.version.map(|v| format!(" · RomM {v}")).unwrap_or_default(),
                auth.username
            ),
        },
        Err(e) => RommCheck { ok: false, message: e },
    })
}

impl Library {
    /// The BIOS folder for one console.
    pub fn bios_dir(&self, system: &str) -> PathBuf {
        self.folder(Place::Bios).join(sanitize(system))
    }

    /// RomM first in the BIOS order: its copy replaces a different one in the folder.
    pub fn bios_from_romm_first(&self) -> bool {
        self.settings().bios().first() == Some(&crate::settings::BiosFrom::Romm)
    }
}

#[derive(Serialize)]
pub struct FolderScan {
    platforms: usize,
    games: usize,
}

#[tauri::command]
pub async fn set_local_folder(lib: State<'_, Library>, path: serde_json::Value) -> Result<FolderScan, String> {
    match crate::platform::storage::Selection::parse(&path)? {
        crate::platform::storage::Selection::Local(folder) => {
            let root = folder.into_path();
            // A default folder may not exist yet: make it. Nothing already there is touched.
            std::fs::create_dir_all(&root).map_err(|e| format!("Could not create {}: {e}", root.display()))?;
            if !root.is_dir() { return Err(format!("{} is not a folder", root.display())); }
            let games = crate::sources::folder::scan(&root);
            let platforms = games.iter().map(|g| &g.platform).collect::<std::collections::HashSet<_>>().len();
            lib.update_config(|c| {
                if let Some(LibrarySource::Romm(auth)) = &c.source { c.romm = Some(auth.clone()); }
                c.source = Some(LibrarySource::Local { path: root });
            })?;
            Ok(FolderScan { platforms, games: games.len() })
        }
        crate::platform::storage::Selection::SafTree { uri, label } => {
            let games = crate::sources::saf::scan_tree(&lib.app_handle, uri.as_str(), AppConfig::PRIMARY).await?;
            let platforms = games.iter().map(|game| &game.platform).collect::<std::collections::HashSet<_>>().len();
            let count = games.len();
            lib.update_config(|c| {
                if let Some(LibrarySource::Romm(auth)) = &c.source { c.romm = Some(auth.clone()); }
                c.source = Some(LibrarySource::SafFolder { uri: uri.as_str().to_string(), label });
            })?;
            Ok(FolderScan { platforms, games: count })
        }
    }
}

#[tauri::command]
pub fn reset_setup(lib: State<'_, Library>) -> Result<(), String> {
    lib.forget_roms();
    let added: Vec<String> = lib.config.locked().sources.iter().map(|s| s.id.clone()).collect();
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

/// How games open on a computer: fullscreen, borderless or windowed.
#[tauri::command]
pub fn window_mode(lib: State<'_, Library>) -> crate::settings::WindowMode {
    lib.settings().window_mode
}

#[tauri::command]
pub fn set_window_mode(lib: State<'_, Library>, mode: crate::settings::WindowMode) -> Result<(), String> {
    lib.update_config(|c| c.settings.window_mode = mode)
}

/// Whether stable installs are offered prereleases as updates.
#[tauri::command]
pub fn prereleases(lib: State<'_, Library>) -> bool {
    lib.settings().prereleases
}

#[tauri::command]
pub fn set_prereleases(lib: State<'_, Library>, on: bool) -> Result<(), String> {
    lib.update_config(|c| c.settings.prereleases = on)
}


// ---------- Sources ----------

/// A readable place for an Android folder: `Internal storage / Roms / SNES`.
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
        LibrarySource::Local { path } | LibrarySource::Downloaded { path } => ("folder", Some(path.to_string_lossy().into_owned()), None),
        LibrarySource::Romm(auth) => ("romm", None, Some(auth.url.clone())),
        LibrarySource::SafFolder { uri, .. } => ("folder", Some(crate::platform::storage::SafUri::parse(uri.clone()).map(|u| crate::platform::storage::display_tree(&u)).unwrap_or_else(|_| uri.clone())), None),
    };
    SourceInfo { id: source.id.clone(), name: source.name.clone(), kind, path, url, connected, error }
}

#[tauri::command]
pub fn list_source_types() -> Vec<crate::sources::registry::SourceTypeInfo> {
    crate::sources::registry::source_types().into_iter().filter(|s| s.id != "romm").collect()
}

/// Every source with whether it can be reached now.
#[tauri::command]
pub async fn list_sources(lib: State<'_, Library>) -> Result<Vec<SourceInfo>, String> {
    let sources = lib.config.locked().all_sources();
    let mut result = Vec::new();
    for source in sources {
        let (connected, error) = match &source.source {
            LibrarySource::Local { path } | LibrarySource::Downloaded { path } => {
                let folder = crate::platform::storage::LocalFolder::parse(path.clone())
                    .map_err(|e| e.to_string());
                match folder {
                    Ok(folder) => { let status = crate::platform::storage::local_status(&folder); (status.available, status.message) },
                    Err(error) => (false, Some(error)),
                }
            },
            LibrarySource::SafFolder { uri, .. } => {
                match crate::platform::storage::SafUri::parse(uri.clone()) {
                    Ok(uri) => match crate::platform::storage::tree_status(&lib.app_handle, &uri).await { Ok(s) => (s.available, s.message), Err(e) => (false, Some(e)) },
                    Err(e) => (false, Some(e)),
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
    let first = lib.config.locked().source.is_none() && lib.config.locked().sources.is_empty();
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
        .locked()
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
    if super::romm_set_up(&lib.config()) {
        return Err("Romora uses one RomM connection. Change it in Settings › RomM.".into());
    }
    let url = romm::normalize_url(&url)?;
    let auth = romm::login(&url, username.trim(), &password).await?;
    let _ = name;
    lib.forget_roms();
    lib.update_config(|cfg| {
        if cfg.source.is_none() || matches!(cfg.source, Some(LibrarySource::Downloaded { .. })) {
            cfg.source = Some(LibrarySource::Romm(auth));
        } else {
            cfg.romm = Some(auth);
        }
    })?;
    let cfg = lib.config();
    let source = SourceConfig { id: AppConfig::PRIMARY.into(), name: url, source: cfg.source.filter(|s| matches!(s, LibrarySource::Romm(_))).unwrap_or_else(|| LibrarySource::Romm(cfg.romm.unwrap())), legacy_ids: true };
    Ok(source_info(&source, true, None))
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
            match crate::platform::storage::Selection::parse(selection)? {
                crate::platform::storage::Selection::Local(folder) => {
                    add_folder_source(lib, folder.path().to_string_lossy().into_owned(), name)
                }
                crate::platform::storage::Selection::SafTree { uri, label } => {
                    let status = crate::platform::storage::tree_status(&lib.app_handle, &uri).await?;
                    if !status.available {
                        return Err(status.message.unwrap_or_else(|| "The selected storage folder is unavailable".into()));
                    }
                    let source = LibrarySource::SafFolder { uri: uri.as_str().to_string(), label: label.clone() };
                    add_source_config(&lib, source, source_name(name, label))
                }
            }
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
        let display = |uri: &str| crate::platform::storage::display_tree(&crate::platform::storage::SafUri::parse(uri).unwrap());
        assert_eq!(display("content://provider/tree/primary%3ARoms%2FSNES"), "Internal storage / Roms / SNES");
        assert_eq!(display("content://provider/tree/ABCD-1234%3ARoms"), "SD card ABCD-1234 / Roms");
        assert_eq!(display("content://provider/other"), "content://provider/other");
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
                client_token_id: None,
                sign_in_token: None,
            }),
        };
        let json = serde_json::to_string(&source_info(&cfg, true, None)).unwrap();
        assert!(json.contains("https://romm.example"));
        assert!(!json.contains("secret-"));
    }
}
