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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_folders_show_a_readable_place() {
        let display = |uri: &str| crate::platform::storage::display_tree(&crate::platform::storage::SafUri::parse(uri).unwrap());
        assert_eq!(display("content://provider/tree/primary%3ARoms%2FSNES"), "Internal storage / Roms / SNES");
        assert_eq!(display("content://provider/tree/ABCD-1234%3ARoms"), "SD card ABCD-1234 / Roms");
        assert_eq!(display("content://provider/other"), "content://provider/other");
    }
}
