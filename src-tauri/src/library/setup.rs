//! Setup: choosing RomM or a folder, signing in, the BIOS source and preferences.

use std::path::PathBuf;

use serde::Serialize;
use tauri::State;

use super::{sanitize, Library};
use crate::config::{BiosSource, LibrarySource, RommAuth, SaveTarget};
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

