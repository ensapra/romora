//! Playing with a `handoff.json` (see `crate::handoff`). When the installed port or emulator
//! ships one for this device, it wins piece by piece over what its Addon says:
//!
//! - launch: its program, `launch.args`, `rom_args` and the Game window setting's option;
//! - files: the game file and BIOS/firmware/keys it lists are imported with its commands,
//!   then `ready` says whether anything is still missing;
//! - saves: with `saves` (ports, or emulators with `per_game`), one archive per game moves
//!   through `saves.export` / `saves.import` and syncs with RomM like any save file. Without
//!   it, the Addon's save rules still apply.
//!
//! A port with a handoff.json no longer runs its recomplauncher.json setup. A command answered
//! "busy" (the game is still running, which Android can't always see) is tried again later.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::{AppHandle, Manager};

use crate::catalog::{Build, Manifest};
use crate::handoff::files::{self, Library as FileLibrary};
use crate::handoff::manifest::{fill, FileType, Handoff, Values};
use crate::handoff::saves::{archive_name, Collected, GameSaves, Restored};
use crate::handoff::Runner;
use crate::library::{GameFile, Library};
use crate::settings::WindowMode;
use super::unplaced;

/// An installed port or emulator's `handoff.json`, and how to reach it.
#[derive(Clone)]
pub(super) struct Found {
    pub handoff: Handoff,
    runner: Arc<dyn Runner + Send + Sync>,
    /// Desktop: the program and the environment it needs. Android: its package.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    program: PathBuf,
    #[cfg_attr(target_os = "android", allow(dead_code))]
    env: Vec<(String, String)>,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    package: String,
    /// When this install began, where Romora can tell: Android says so; on a computer, when the
    /// one before it was removed with everything in its folder.
    install: Option<i64>,
}

/// Where Romora notes what it gave an installed port or emulator.
fn notes_file(app: &AppHandle, id: &str, kind: &str) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("handoff").join(format!("{}.{kind}", crate::library::sanitize(id))))
}

/// A port or emulator was uninstalled and nothing of it is left: the next install starts over.
pub(crate) fn uninstalled(app: &AppHandle, id: &str) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    if let Err(e) = notes_file(app, id, "removed").and_then(|p| crate::save_files::write(&p, now.to_string().as_bytes())) {
        log::warn!("{id}: could not note that it was uninstalled: {e}");
    }
}

#[cfg(not(target_os = "android"))]
fn read(path: &Path) -> Option<Handoff> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > crate::handoff::manifest::MAX_BYTES as u64 {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    Handoff::parse(&text).map_err(|e| log::warn!("{}: {e}", path.display())).ok()
}

/// Desktop: `handoff.json` at the top of the install (or of its one wrapped folder), in a
/// `.app`'s `Contents/Resources`, or inside an AppImage. Returns it with the program and
/// environment to start.
#[cfg(not(target_os = "android"))]
fn find_desktop(install: &Path, m: &Manifest) -> Option<(Handoff, PathBuf, Vec<(String, String)>)> {
    use super::{bundle, recomp, spec};
    let program_in = |h: &Handoff, base: &Path| -> Option<PathBuf> {
        let path = base.join(h.program()?);
        crate::recomp::paths::confined(base, &path).map_err(|e| log::warn!("handoff.json: {e}")).ok()?;
        let path = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) && path.is_dir() { bundle::executable(&path, &m.id, &m.name)? } else { path };
        path.is_file().then(|| {
            spec::ensure_executable(&path);
            path
        })
    };
    let owner = recomp::metadata_root(install).to_path_buf();
    let mut roots = vec![install.to_path_buf()];
    if owner != install {
        roots.push(owner.clone());
    }
    let wrapped: Vec<PathBuf> = std::fs::read_dir(install).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect();
    if wrapped.len() == 1 {
        roots.push(wrapped[0].clone());
    }
    for root in &roots {
        if let Some(h) = read(&root.join("handoff.json")) {
            if let Some(program) = program_in(&h, root) {
                return Some((h, program, Vec::new()));
            }
        }
        for app in bundle::list_bundles(root) {
            if let Some(h) = read(&app.join("Contents/Resources/handoff.json")) {
                let base = app.parent().unwrap_or(root);
                if let Some(program) = program_in(&h, base) {
                    return Some((h, program, Vec::new()));
                }
            }
        }
    }
    // An AppImage: its AppDir holds the file, and AppRun starts the program inside.
    let appdir = recomp::extract_appimage(&owner).map_err(|e| log::warn!("AppImage: {e}")).ok()??;
    let h = read(&appdir.join("handoff.json"))?;
    program_in(&h, &appdir)?;
    let (apprun, env) = recomp::appimage_fallback(&appdir).ok()??;
    Some((h, apprun, env))
}

/// The installed port or emulator's `handoff.json` for this device, if it ships one.
pub(super) async fn locate(app: &AppHandle, m: &Manifest, build: &Build, install_dir: &Path) -> Option<Found> {
    #[cfg(not(target_os = "android"))]
    {
        let _ = build;
        let install = notes_file(app, &m.id, "removed").ok().and_then(|p| std::fs::read_to_string(p).ok()?.trim().parse().ok());
        let (folder, m) = (install_dir.to_path_buf(), m.clone());
        let (handoff, program, env) = tauri::async_runtime::spawn_blocking(move || find_desktop(&folder, &m)).await.ok()??;
        let runner = Arc::new(crate::handoff::command::Desktop { program: program.clone(), env: env.clone() });
        Some(Found { handoff, runner, program, env, package: String::new(), install })
    }
    #[cfg(target_os = "android")]
    {
        let _ = install_dir;
        let package = crate::apps::android_package(&app.state::<Library>(), &m.id).or_else(|| build.android.as_ref().map(|a| a.package.clone()))?;
        let p = package.clone();
        let (text, install) = tauri::async_runtime::spawn_blocking(move || Some((crate::handoff::android::manifest(&p).ok()??, crate::platform::applications::installed_at(&p)))).await.ok()??;
        let handoff = Handoff::parse(&text).map_err(|e| log::warn!("{package}: {e}")).ok()?;
        handoff.program()?;
        let runner = Arc::new(crate::handoff::android::App { app: app.clone(), package: package.clone() });
        Some(Found { handoff, runner, program: PathBuf::new(), env: Vec::new(), package, install })
    }
}

impl Found {
    /// Whether the game file has to be on this device: emulators open it, ports import it.
    pub fn needs_rom(&self) -> bool {
        self.handoff.kind == crate::handoff::manifest::Kind::Emulator || self.handoff.files.iter().any(|f| f.kind == FileType::Game)
    }

    fn game_id(&self, game: &GameFile) -> Option<String> {
        self.handoff.game_for(&game.title).map(|g| g.id.clone())
    }

    /// The game's saves through Handoff, when its `handoff.json` keeps them per game.
    pub fn game_saves(&self, m: &Manifest, game: &GameFile) -> Option<GameSaves> {
        let saves = self.handoff.saves_per_game()?.clone();
        Some(GameSaves {
            name: archive_name(&m.id, &saves),
            rom: (self.handoff.kind == crate::handoff::manifest::Kind::Emulator).then(|| game.path.clone()),
            game: self.game_id(game),
            dir: game.save_dir.clone(),
            label: self.handoff.name.clone(),
            install: self.install,
            outlive_install: cfg!(not(target_os = "android")),
            saves,
        })
    }

    /// Start arguments with the Game window option, filled for this device.
    fn start_args(&self, game: &GameFile, window: WindowMode) -> Result<Vec<String>, String> {
        let entry = self.handoff.game_for(&game.title);
        let with_rom = self.handoff.kind == crate::handoff::manifest::Kind::Emulator;
        let rom = if cfg!(target_os = "android") { "-".to_string() } else { game.path.to_string_lossy().into_owned() };
        let args = self.handoff.start_args(entry, with_rom, window, None);
        fill(&args, &Values { rom: Some(&rom), file: None, game: entry.map(|g| g.id.as_str()) })
    }

    /// Desktop: the program to start, `HANDOFF=1` and `launch.env` set.
    #[cfg(not(target_os = "android"))]
    pub fn command(&self, game: &GameFile, window: WindowMode) -> Result<super::spec::Command, String> {
        let mut env = self.env.clone();
        env.extend(self.handoff.env());
        env.push(("HANDOFF".into(), "1".into()));
        Ok(super::spec::Command {
            program: self.program.clone(),
            args: self.start_args(game, window)?,
            cwd: self.program.parent().unwrap_or(Path::new("")).to_path_buf(),
            env,
            completion: None,
        })
    }

    /// Android: opens the app, with the game file for an emulator.
    #[cfg(target_os = "android")]
    pub fn launch(&self, app: &AppHandle, game: &GameFile, window: WindowMode) -> Result<(), String> {
        let args = self.start_args(game, window)?;
        let rom = (self.handoff.kind == crate::handoff::manifest::Kind::Emulator).then_some(game.path.as_path());
        crate::handoff::android::launch(app, &self.package, &args, rom, self.handoff.launch.close_notice).map_err(|e| format!("Android could not open {}: {e}", self.handoff.name))
    }

    /// Imports the files the game needs (BIOS from RomM first, when it has them) and runs
    /// `ready`. An error means the game can't start yet.
    pub async fn set_up(&self, app: &AppHandle, m: &Manifest, game: &GameFile) -> Result<Vec<String>, String> {
        let lib = app.state::<Library>();
        let systems: std::collections::BTreeSet<String> = self.handoff.files.iter().filter(|f| f.kind != FileType::Game).map(|f| f.system.clone().unwrap_or_else(|| game.platform.clone())).collect();
        if !systems.is_empty() {
            if let Ok(auth) = lib.romm_auth().await {
                for system in &systems {
                    if let Err(crate::romm::FirmwareError::Failed(e)) = crate::autosetup::firmware::sync(&auth, system, &lib.bios_dir(system), lib.bios_from_romm_first()).await {
                        log::warn!("Firmware from RomM for {system}: {e}");
                    }
                }
            }
        }
        if self.handoff.files.is_empty() && self.handoff.ready.is_none() {
            return Ok(Vec::new());
        }
        let state = notes_file(app, &m.id, "json")?;
        let bios_root = lib.folder(crate::storage::Place::Bios);
        let (found, game) = (self.clone(), game.clone());
        tauri::async_runtime::spawn_blocking(move || {
            let mut imported: BTreeMap<String, String> = std::fs::read(&state).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let bios_dir = |system: &str| bios_root.join(crate::library::sanitize(system));
            let lib = FileLibrary { rom: &game.path, bios_dir: &bios_dir, system: &game.platform };
            let entry = found.handoff.game_for(&game.title);
            let result = files::set_up(&found.handoff, entry, &lib, found.runner.as_ref(), found.install, &mut imported);
            if let Some(dir) = state.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&state, serde_json::to_vec(&imported).unwrap_or_default());
            result
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Before playing: gives the game the latest synced saves.
    pub async fn restore(&self, app: &AppHandle, held: &crate::saves::SyncHeld, game: &GameFile, saves: &GameSaves) -> Result<Restored, String> {
        let on_romm = unplaced::OnRomm::of(&app.state::<Library>(), game, held).await;
        let (runner, saves) = (self.runner.clone(), saves.clone());
        tauri::async_runtime::spawn_blocking(move || saves.restore(runner.as_ref(), &|file, held| on_romm.asks(file, held))).await.map_err(|e| e.to_string())?
    }

    /// Android: the app that runs it.
    #[cfg(target_os = "android")]
    pub fn package(&self) -> &str {
        &self.package
    }

    /// Android: whether the game said it has closed (games with `close_notice`). Answered once.
    pub async fn closed(&self, app: &AppHandle) -> bool {
        #[cfg(target_os = "android")]
        if self.handoff.launch.close_notice {
            let (app, package) = (app.clone(), self.package.clone());
            return tauri::async_runtime::spawn_blocking(move || crate::handoff::android::closed(&app, &package)).await.unwrap_or(false);
        }
        let _ = app;
        false
    }

    /// After playing: puts the game's saves in its save folder when they changed.
    pub async fn collect(&self, app: &AppHandle, held: &crate::saves::SyncHeld, game: &GameFile, saves: &GameSaves) -> Result<Collected, String> {
        let on_romm = unplaced::OnRomm::of(&app.state::<Library>(), game, held).await;
        let (runner, saves) = (self.runner.clone(), saves.clone());
        let (collected, aside) = tauri::async_runtime::spawn_blocking(move || {
            let aside = std::sync::atomic::AtomicBool::new(false);
            let collected = saves.collect(runner.as_ref(), &unplaced::noting(&|file, held| on_romm.asks(file, held), &aside));
            (collected, aside.into_inner())
        })
        .await
        .map_err(|e| e.to_string())?;
        if aside {
            app.state::<super::Launcher>().tell(&game.id, unplaced::kept_aside(&game.title));
        }
        collected
    }
}

/// Whether the game's saves only come out through Handoff, which takes Romora's window.
pub(super) fn keeps_saves(lib: &Library, m: &Manifest) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    if let Some(package) = super::app_folders::package(lib, m, "android") {
        let text = crate::handoff::android::manifest(&package)?;
        return Ok(text.and_then(|t| Handoff::parse(&t).ok()).is_some_and(|h| h.saves_per_game().is_some()));
    }
    let _ = (lib, m);
    Ok(false)
}

/// The game's Handoff saves, for the way to play it was last played with (Android's quiet
/// sync after returning). None when that way to play has no per-game Handoff saves.
pub(super) async fn saves_for(app: &AppHandle, m: &Manifest, game: &GameFile) -> Option<(Found, GameSaves)> {
    let build = m.build_for(crate::catalog::current_platform())?.clone();
    let install = super::install::installed(app, &m.id).map(|i| PathBuf::from(i.path)).unwrap_or_default();
    let dir = if install.is_file() { install.parent().map(Path::to_path_buf).unwrap_or_default() } else { install };
    let found = locate(app, m, &build, &dir).await?;
    let saves = found.game_saves(m, game)?;
    Some((found, saves))
}
