//! Playing a game: pick the way to play, make sure it and the ROM are here, start it,
//! wait for it to close, then count the time played and sync the saves.
//!
//! - `spec`: what to run (pure, tested)
//! - `records`: chosen way to play and play time per game
//! - `bridge`: saves between the emulator's folder and the game's save folder
//! - `unplaced`: a save that never got into the program, against one the program has
//! - `save_folder`: which folder that is, and (Android) how Romora reaches it
//! - `app_folders`: Android folders reached through a document provider
//! - `bundle`: the program inside a macOS `.app`
//! - `install`: waits for the ROM and app downloads
//! - `process`: starts the program or the Android intent
//! - `handoff`: a port or emulator's own `handoff.json` (launch, files, saves)

mod app_folders;
pub(crate) mod bridge;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod shared;
#[cfg(target_os = "android")]
pub(crate) mod android;
#[cfg(not(target_os = "android"))]
mod bundle;
pub mod container_rescue;
mod handoff;
pub(crate) use handoff::uninstalled as forget_uninstalled;
pub(crate) mod install;
#[cfg(target_os = "android")]
mod game_watch;
mod lifecycle;
mod outside_saves;
mod play;
mod quiet_sync;
#[cfg(target_os = "android")]
pub(crate) use outside_saves::check_now as check_saves_now;
pub use quiet_sync::on_start as sync_waiting_saves;
pub(crate) use quiet_sync::{after_uninstall, collect_before_uninstall, collect_waiting as collect_waiting_saves, Waiting};
#[cfg(not(target_os = "android"))]
mod process;
#[cfg(not(target_os = "android"))]
mod recomp;
pub mod records;
mod save_folder;
mod session;
mod spec;
mod tree_saves;
pub(crate) mod unplaced;
mod status;
mod switch_users;
mod unused_saves;

use crate::background::Core;
use crate::locks::MutexExt;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::catalog::{self, Kind, Manifest};
use crate::library::{GameFile, Library};
use crate::{autosetup, favourites, options, romm, save_support, saves};
#[cfg(not(target_os = "android"))]
use status::emit_setup_status;
use status::{emit, emit_failure, Failure, Stage};
use lifecycle::{android_focus_changed, SessionCompletion};

pub use records::{Records, iso};

/// Checks that `folder` holds `m`'s program for this device (or a port's setup profile), so a
/// copy the player installed themselves can be used. Desktop only.
#[cfg(not(target_os = "android"))]
pub async fn check_program_in(folder: &Path, m: &Manifest) -> Result<(), String> {
    let build = m.build_for(catalog::current_platform()).ok_or_else(|| format!("{} has no build for this device", m.name))?;
    if m.kind == Kind::Port && recomp::has_profile(folder).await? {
        return Ok(());
    }
    spec::resolve_program(folder, build, &m.id, &m.name)
        .map(drop)
        .map_err(|_| format!("Romora couldn't find {} in that folder. Choose the folder that holds its program.", m.name))
}

/// Whether `ext` (lower case) is a file type emulators keep a game's save in.
pub fn is_save_extension(ext: &str) -> bool {
    bridge::SAVE_EXTENSIONS.contains(&ext)
}
pub(crate) use bridge::{archive_name, location as save_location};
#[cfg(test)]
pub use spec::arg_templates;

/// A game being played right now. One at a time.
struct Running {
    game_id: String,
    started: Instant,
    session_started: bool,
    finishing: bool,
    left_app: bool,
}
/// One in the process (`background::Core`); a clone is the same one.
#[derive(Clone)]
pub struct Launcher(std::sync::Arc<Inner>);

impl std::ops::Deref for Launcher {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

pub struct Inner {
    pub records: Records,
    running: Mutex<Option<Running>>,
    /// What happened to a game's saves that the player still has to hear about, by game. Saves
    /// come back at moments that show nothing (before an update, or a change of playthrough), so
    /// it waits for the game's next message.
    news: Mutex<BTreeMap<String, String>>,
}

impl Launcher {
    /// A game is open now.
    pub fn is_playing(&self) -> bool {
        self.running().is_some()
    }

    /// A game played with port or emulator `app_id` is open now.
    pub fn is_playing_with(&self, app_id: &str) -> bool {
        let game = self.running().as_ref().filter(|r| r.session_started).map(|r| r.game_id.clone());
        game.is_some_and(|id| self.records.get(&id).choice.as_deref() == Some(app_id))
    }

    pub fn new(data_dir: &Path) -> Self {
        Self(std::sync::Arc::new(Inner { records: Records::load(data_dir), running: Mutex::new(None), news: Mutex::default() }))
    }

    /// See `news`.
    fn tell(&self, game_id: &str, news: String) {
        self.news.locked().insert(game_id.to_string(), news);
    }

    /// Takes what the player has to hear about the game's saves: the caller tells them.
    fn news(&self, game_id: &str) -> Option<String> {
        self.news.locked().remove(game_id)
    }

    fn running(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.running.locked()
    }
}

fn manifest(id: &str) -> Result<Manifest, String> {
    catalog::find(id).ok_or_else(|| format!("{id} is not in any enabled Addon"))
}

/// The player's choice for this game when it can still play it here, else the top option.
async fn choose(app: &AppHandle, game: &GameFile, requested: Option<String>) -> Result<Manifest, String> {
    let ranked = favourites::ranked(
        &app.state::<favourites::Favourites>(),
        options::Game { platform: game.platform.clone(), title: game.title.clone(), sha1: game.sha1.clone(), igdb: game.igdb },
    );
    let saved = app.state::<Launcher>().records.get(&game.id).choice;
    let id = [requested, saved]
        .into_iter()
        .flatten()
        .find(|id| ranked.iter().any(|o| &o.id == id))
        .or_else(|| ranked.first().map(|o| o.id.clone()))
        .ok_or_else(|| format!("Nothing in the catalog plays {} games on this device yet", game.platform))?;
    manifest(&id)
}

/// Whether an emulator reads one save file named like the game.
pub(crate) fn names_saves_after_game(m: &Manifest, system: &str) -> bool {
    bridge::location(&m.saves, catalog::current_platform(), system).is_none_or(|l| l.matching == catalog::SaveMatching::Rom)
}

/// How the way this game is played takes a save the player imports.
pub(crate) async fn takes_saves(app: &AppHandle, game: &GameFile) -> saves::Takes {
    let Ok(m) = choose(app, game, None).await else { return saves::Takes::File(None) };
    let own_way = bridge::location(&m.saves, catalog::current_platform(), &game.platform);
    match own_way.map(|l| l.matching) {
        Some(catalog::SaveMatching::GameFolders) => saves::Takes::GameFolders,
        // Ports without a location say in their setup profile where their files go.
        None if m.kind == Kind::Port => saves::Takes::Folder,
        None | Some(catalog::SaveMatching::Rom) => saves::Takes::File(crate::save_formats::of(&m, &game.platform).map(|f| f.ext.clone())),
        Some(catalog::SaveMatching::Changed) => saves::Takes::Named,
        Some(catalog::SaveMatching::Tree) => saves::Takes::Folder,
    }
}

/// The archive the way this game is played keeps its saves in, when it keeps a folder of them.
pub(crate) async fn save_archive(app: &AppHandle, game: &GameFile) -> Option<String> {
    let m = choose(app, game, None).await.ok()?;
    archive_for(app, game, &m).await
}

async fn archive_for(app: &AppHandle, game: &GameFile, m: &Manifest) -> Option<String> {
    let own = bridge::location(&m.saves, catalog::current_platform(), &game.platform);
    #[cfg(not(target_os = "android"))]
    if m.kind == Kind::Port {
        let profile = match install_dir_of(app, &m.id) {
            Some(dir) => recomp::has_profile(&dir).await.unwrap_or(false),
            None => false,
        };
        if profile || own.is_none() {
            return Some(crate::save_formats::port_archive(&m.id));
        }
    }
    #[cfg(target_os = "android")]
    let _ = app;
    own.and_then(archive_name)
}

/// The port or emulator each of a game's save files belongs to, by name, where it can be told.
#[tauri::command]
pub async fn save_programs(app: AppHandle, lib: State<'_, Library>, id: String, files: Vec<String>) -> Result<std::collections::HashMap<String, String>, String> {
    let game = lib.game_file(&id).await?;
    let played = choose(&app, &game, None).await.ok();
    let catalog = catalog::all();
    Ok(files
        .into_iter()
        .filter_map(|file| {
            // A version RomM tagged with its time is the same program's save.
            let name = crate::save_formats::program(&catalog, played.as_ref(), &game.platform, &crate::save_files::untagged(&file))?.name.clone();
            Some((file, name))
        })
        .collect())
}

/// Starts getting a game ready: remembers the chosen way to play, then downloads the ROM
/// and installs the recomp or emulator in the background. Called by the download picker.
/// An emulator the player installs from its store page answers with that page instead, for
/// the player to open; Romora finds the app once Android has it.
#[tauri::command]
pub async fn prepare_game(app: AppHandle, id: String, option: Option<String>) -> Result<Option<String>, String> {
    let game = app.state::<Library>().game_file(&id).await?;
    let chosen = match &option {
        Some(o) => Some(choose(&app, &game, Some(o.clone())).await?),
        None => None,
    };
    if let Some(m) = &chosen {
        app.state::<Launcher>().records.update(&id, |r| r.choice = Some(m.id.clone()))?;
    }
    if !game.downloaded {
        crate::downloads::queue_game(&app, &id)?;
    }
    // On Android the queue fetches the emulator's APK and then opens Android's install screen.
    if let Some(m) = chosen {
        if install::installed(&app, &m.id).is_none() {
            if let Some(store) = crate::downloads::store_page(&m.id) {
                return Ok(Some(store));
            }
            crate::downloads::queue_app(&app, &m.id)?;
        }
    }
    Ok(None)
}

/// The catalog id the player picked for a game, if any.
#[tauri::command]
pub fn game_choice(launcher: State<'_, Launcher>, id: String) -> Option<String> {
    launcher.records.get(&id).choice
}

/// How a game is set up to play: the picked port or emulator, its kind, and whether it is
/// on this device yet.
#[derive(Debug, Serialize)]
pub struct GameSetup {
    pub option: String,
    pub kind: Kind,
    pub installed: bool,
}

/// Every game's way to play, for the "Port" or "Emu" tag on its card.
#[tauri::command]
pub async fn game_setups(app: AppHandle) -> BTreeMap<String, GameSetup> {
    let catalog = catalog::all();
    let installed: Vec<String> = crate::apps::installed_apps(app.clone()).unwrap_or_default().into_iter().map(|i| i.id).collect();
    app.state::<Launcher>()
        .records
        .choices()
        .into_iter()
        .filter_map(|(game, option)| {
            let m = catalog.iter().find(|m| m.id == option)?;
            let installed = installed.contains(&option);
            Some((game, GameSetup { kind: m.kind, installed, option }))
        })
        .collect()
}

/// Sets the way to play a game without downloading anything.
#[tauri::command]
pub async fn set_game_choice(app: AppHandle, id: String, option: String) -> Result<(), String> {
    manifest(&option)?;
    app.state::<Launcher>().records.update(&id, |r| r.choice = Some(option))
}

/// Whether Play hands this game's port the game so it starts past the port's own launcher.
#[tauri::command]
pub fn game_skip_to_game(launcher: State<'_, Launcher>, id: String) -> bool {
    launcher.records.get(&id).skip_to_game
}

#[tauri::command]
pub fn set_game_skip_to_game(launcher: State<'_, Launcher>, id: String, skip: bool) -> Result<(), String> {
    launcher.records.update(&id, |r| r.skip_to_game = skip)
}

/// The folder an installed catalog app lives in.
#[cfg(not(target_os = "android"))]
fn install_dir_of(app: &AppHandle, catalog_id: &str) -> Option<PathBuf> {
    let path = PathBuf::from(install::installed(app, catalog_id)?.path);
    Some(if path.is_file() { path.parent().unwrap_or(Path::new("")).to_path_buf() } else { path })
}

/// Whether a game's port ships a recomplauncher setup profile that can be run again.
#[tauri::command]
pub async fn native_setup_available(app: AppHandle, id: String) -> Result<bool, String> {
    #[cfg(not(target_os = "android"))]
    {
        let game = app.state::<Library>().game_file(&id).await?;
        let m = choose(&app, &game, None).await?;
        if m.kind != Kind::Port { return Ok(false); }
        let Some(dir) = install_dir_of(&app, &m.id) else { return Ok(false) };
        recomp::has_profile(&dir).await
    }
    #[cfg(target_os = "android")]
    { let _ = (app, id); Ok(false) }
}

/// Reopens a port's setup profile so a player can replace bad inputs or retry it.
#[tauri::command]
pub async fn native_setup(app: AppHandle, id: String, pad: Option<String>) -> Result<(), String> {
    native_setup_inner(app, id, pad, true).await
}

async fn native_setup_inner(app: AppHandle, id: String, pad: Option<String>, reconfigure: bool) -> Result<(), String> {
    #[cfg(not(target_os = "android"))]
    {
        {
            let launcher = app.state::<Launcher>();
            let mut running = launcher.running();
            if let Some(current) = running.as_ref() {
                return Err(if current.game_id == id { "This game is already being set up or played".into() } else { "Another game is still being set up or played".into() });
            }
            *running = Some(Running { game_id: id.clone(), started: Instant::now(), session_started: false, finishing: false, left_app: false });
        }
        let result: Result<(), String> = async {
            let mut game = app.state::<Library>().game_file(&id).await?;
            let m = choose(&app, &game, None).await?;
            if m.kind != Kind::Port { return Err("This game does not use a port setup profile".into()); }
            let dir = install_dir_of(&app, &m.id).ok_or_else(|| format!("{} is not installed", m.name))?;
            if !recomp::has_profile(&dir).await? { return Err("This installed port has no recomplauncher.json setup profile".into()); }
            let repo = m.repo_for(catalog::current_platform()).to_string();
            let begun = recomp::begin(&app, &dir, &game, &m, &repo, pad.as_deref(), reconfigure).await?;
            let needs_original = begun.needs_original;
            let Some(pending) = begun.pending else {
                return Err(match begun.problem {
                    Some(why) => format!("{}'s setup profile can't be used: {why}", m.name),
                    None => format!("{}'s setup profile could not be found", m.name),
                });
            };
            if needs_original {
                install::ensure_rom(&app, &game).await?;
                game.downloaded = true;
            }
            session::before_play(saves::sync_game(&app.state::<Library>(), &id).await, true)?;
            unused_saves::bring_in(&app, &game, &m).await?;
            pending.saves.restore()?;
            let prepared = recomp::prepare(&app, pending, &game, &m, true).await?;
            prepared.saves.allow_capture()?;
            Ok(())
        }.await;
        app.state::<Launcher>().running().take();
        match result {
            Ok(()) => { emit_setup_status(&app, &id, Stage::Finished, None); Ok(()) }
            Err(error) => { emit_setup_status(&app, &id, Stage::Failed, Some(error.clone())); Err(error) }
        }
    }
    #[cfg(target_os = "android")]
    { let _ = (app, id, pad, reconfigure); Err("Port setup is available on computers only".into()) }
}

/// The game being played, if any.
#[tauri::command]
pub fn running_game(launcher: State<'_, Launcher>) -> Option<String> {
    launcher.running().as_ref().map(|r| r.game_id.clone())
}

/// Before Play, or again after the player answered: syncs the game's saves (and saves an
/// Android session left waiting) and returns what the player has to decide, if anything:
/// RomM unreachable, both copies changed, a save gone from RomM, or a save that isn't used yet.
#[tauri::command]
pub async fn check_saves(app: AppHandle, id: String) -> Result<session::SaveQuestion, String> {
    let lib = app.state::<Library>();
    let game = match lib.game_file(&id).await {
        Err(_) if !lib.saves_on_romm() => return Ok(session::SaveQuestion::default()),
        game => game?,
    };
    let result = if !lib.saves_on_romm() {
        Ok(saves::Report::default())
    } else {
        match quiet_sync::settle(&app, &id).await {
            // Still open (Android): its saves sync once it closes; Play says so.
            Ok(_) => saves::sync_game(&app.state::<Library>(), &id).await,
            Err(e) => Err(e),
        }
    };
    let mut question = session::SaveQuestion::new(&id, session::When::BeforePlay, result, saves::has_save(&game.save_dir));
    if let Ok(m) = choose(&app, &game, None).await {
        question.unused = unused_saves::question(&app, &game, &m, m.build_for(catalog::current_platform())).await;
        question.program = m.name;
    }
    Ok(question)
}

/// A game's info is open: syncs its saves with RomM so a save uploaded from another device (or
/// from this one after an Android game closed) shows up and is the one in use. Saves an
/// Android session left waiting are collected first. Nothing while the game is open: its saves
/// sync when it closes, and a download now would sit under the running game.
#[tauri::command]
pub async fn refresh_saves(app: AppHandle, id: String) -> Result<saves::Report, String> {
    let launcher = app.state::<Launcher>();
    if launcher.running().as_ref().is_some_and(|r| r.game_id == id) {
        return Ok(saves::Report::default());
    }
    if launcher.records.get(&id).pending_sync.is_some() {
        return match quiet_sync::settle(&app, &id).await? {
            quiet_sync::Settled::Synced(report) | quiet_sync::Settled::OutOfReach(report) => Ok(report),
            quiet_sync::Settled::StillOpen => Ok(saves::Report::default()),
        };
    }
    saves::sync_game(&app.state::<Library>(), &id).await
}

/// Before Play: the save Romora would have to convert for the game's way to play, so the
/// player can choose what happens to it. None when nothing needs converting (a rename is not
/// asked about). Syncs the game's saves first so the answer is about the latest save.
#[tauri::command]
pub async fn save_conversion(app: AppHandle, id: String, option: Option<String>, synced: Option<bool>) -> Result<Option<crate::save_formats::Plan>, String> {
    let game = app.state::<Library>().game_file(&id).await?;
    let m = choose(&app, &game, option).await?;
    if m.kind != Kind::Emulator {
        return Ok(None);
    }
    // `check_saves` just synced them, unless the player chose to play offline.
    if !synced.unwrap_or(false) {
        let _ = saves::sync_game(&app.state::<Library>(), &id).await;
    }
    let plan = crate::save_formats::plan(&catalog::all(), &m, &game.platform, &game.save_dir, &game.path);
    Ok(plan.filter(|p| p.converts))
}

/// Plays a game with the chosen (or best) recomp or emulator. Returns at once; progress
/// arrives as `game-status` events.
#[tauri::command]
pub async fn play_game(
    app: AppHandle,
    id: String,
    option: Option<String>,
    pad: Option<String>,
    save_choice: Option<crate::save_formats::SaveChoice>,
    offline: Option<bool>,
) -> Result<(), String> {
    {
        let launcher = app.state::<Launcher>();
        let mut running = launcher.running();
        if let Some(r) = running.as_ref() {
            return Err(if r.game_id == id { "This game is already running".into() } else { "Another game is still running".into() });
        }
        // Hold the slot while preparing so a second press does not start it twice.
        *running = Some(Running { game_id: id.clone(), started: Instant::now(), session_started: false, finishing: false, left_app: false });
    }
    tauri::async_runtime::spawn(async move {
        if let Err(e) = play::run(&app, &id, option, pad, save_choice, offline.unwrap_or(false)).await {
            app.state::<Launcher>().running().take();
            emit_failure(&app, &id, e);
        }
    });
    Ok(())
}


fn start_session(app: &AppHandle) -> (Instant, i64) {
    let started = Instant::now();
    if let Some(r) = app.state::<Launcher>().running().as_mut() {
        r.started = started;
        r.session_started = true;
    }
    (started, crate::romm::now())
}

/// Makes sure the BIOS, firmware and key files an emulator needs for a console are in the
/// console's BIOS folder, fetching what RomM has when signed in: with RomM first in the BIOS
/// order its copy replaces a different one, otherwise it only fills in missing files.
/// Offline or without RomM, the files already there have to do.
async fn ensure_bios(app: &AppHandle, m: &Manifest, system: &str) -> Result<(), autosetup::MissingBios> {
    if !autosetup::uses_bios(m, system) {
        return Ok(());
    }
    let lib = app.state::<Library>();
    let dir = lib.bios_dir(system);
    let mut not_allowed = false;
    {
        if let Ok(auth) = lib.romm_auth().await {
            match autosetup::firmware::sync(&auth, system, &dir, lib.bios_from_romm_first()).await {
                Err(romm::FirmwareError::NotAllowed) => not_allowed = true,
                Err(romm::FirmwareError::Failed(e)) => eprintln!("Firmware from RomM for {system}: {e}"),
                Ok(_) => {}
            }
        }
    }
    autosetup::check_bios(m, system, &dir, not_allowed)
}

/// Emulator auto-setup before a desktop launch: BIOS files, then the emulator's own
/// settings. Returns the emulator's environment and its filled launch arguments.
#[cfg(not(target_os = "android"))]
async fn set_up(app: &AppHandle, m: &Manifest, game: &GameFile, program: &Path, install: &Path, args: &[String]) -> Result<(autosetup::Env, Vec<String>), Failure> {
    ensure_bios(app, m, &game.platform).await?;
    Ok(configure_emulator(app, m, game, program, install, args)?)
}

/// The emulator's own settings for this game, once its BIOS files are in place, and the
/// launch arguments (`args`, unfilled) with every setup placeholder filled.
#[cfg(not(target_os = "android"))]
fn configure_emulator(app: &AppHandle, m: &Manifest, game: &GameFile, program: &Path, install: &Path, args: &[String]) -> Result<(autosetup::Env, Vec<String>), String> {
    let lib = app.state::<Library>();
    let emulators = lib.folder(crate::storage::Place::Emulators);
    let bios_dir = lib.bios_dir(&game.platform);
    let ra_login = app.state::<crate::achievements::Achievements>().emulator_login();
    let version = install::installed(app, &m.id).map(|i| i.version.trim_start_matches('v').to_string()).unwrap_or_default();
    let l = autosetup::Launch {
        manifest: m,
        platform: catalog::current_platform(),
        system: &game.platform,
        program,
        install,
        rom: &game.path,
        saves: &game.save_dir,
        emulators: &emulators,
        bios_dir: &bios_dir,
        achievements: ra_login.as_ref(),
        window: lib.settings().window_mode,
        app_version: &version,
    };
    Ok((autosetup::configure(&l)?, autosetup::fill_args(&l, args)?))
}

/// Gets a game's way to play ready without starting it: BIOS, firmware and keys (from
/// RomM when that is the BIOS source) and, once the emulator is installed, its settings.
/// Returns what is missing, if anything; the game cannot start until it is there.
#[tauri::command]
pub async fn setup_game(app: AppHandle, id: String, option: Option<String>) -> Result<Option<autosetup::MissingBios>, String> {
    let game = app.state::<Library>().game_file(&id).await?;
    let m = choose(&app, &game, option).await?;
    // A handoff.json imports its own files; the game file comes with Play when it isn't here yet.
    if let (Some(installed), Some(build)) = (install::installed(&app, &m.id), m.build_for(catalog::current_platform())) {
        let path = PathBuf::from(installed.path);
        let dir = if path.is_file() { path.parent().unwrap_or(Path::new("")).to_path_buf() } else { path };
        if let Some(h) = handoff::locate(&app, &m, build, &dir).await {
            app.state::<Launcher>().records.update(&id, |r| r.choice = Some(m.id.clone()))?;
            if !h.needs_rom() || game.downloaded {
                h.set_up(&app, &m, &game).await?;
            }
            return Ok(None);
        }
    }
    #[cfg(not(target_os = "android"))]
    if m.kind == Kind::Port {
        app.state::<Launcher>().records.update(&id, |r| r.choice = Some(m.id.clone()))?;
        if let Some(dir) = install_dir_of(&app, &m.id) {
            if recomp::has_profile(&dir).await? {
                native_setup_inner(app.clone(), id.clone(), None, false).await?;
            }
        }
        return Ok(None);
    }
    if let Err(missing) = ensure_bios(&app, &m, &game.platform).await {
        return Ok(Some(missing));
    }
    #[cfg(not(target_os = "android"))]
    if let Some(installed) = install::installed(&app, &m.id) {
        let platform = catalog::current_platform();
        if let Some(build) = m.build_for(platform) {
            let install_path = PathBuf::from(installed.path);
            let install_dir = if install_path.is_file() { install_path.parent().unwrap_or(Path::new("")).to_path_buf() } else { install_path.clone() };
            let program = spec::resolve_program(&install_path, build, &m.id, &m.name)?;
            configure_emulator(&app, &m, &game, &program, &install_dir, &[])?;
        }
    }
    Ok(None)
}

/// Opens a console's BIOS folder (creating it) in the file manager.
#[tauri::command]
pub fn open_bios_folder(app: AppHandle, system: String) -> Result<(), String> {
    let dir = app.state::<Library>().bios_dir(&system);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    crate::platform::open_folder(&app, &dir)
}

/// Opens the folder that holds a game's ROM (`which = "rom"`) or its saves (`"saves"`,
/// created if missing) in the file manager.
#[tauri::command]
pub async fn open_game_folder(app: AppHandle, id: String, which: String) -> Result<(), String> {
    let lib = app.state::<Library>();
    let dir = match which.as_str() {
        "rom" => {
            let file = lib.game_file(&id).await?.path;
            if file.is_dir() { file } else { file.parent().map(Path::to_path_buf).ok_or("This game has no folder yet")? }
        }
        "saves" => {
            let dir = crate::saves::save_dir(&lib, &id).await?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
            dir
        }
        _ => return Err(format!("unknown folder {which}")),
    };
    if !dir.is_dir() {
        return Err("The game isn't on this device yet".into());
    }
    crate::platform::open_folder(&app, &dir)
}

/// Brings the emulator's (or port's) saves back to the game's save folder. A save a newer
/// one replaces is kept first, as a new file in the game's backups: saves are never lost.
pub(super) async fn collect_saves(core: &Core, held: &saves::SyncHeld, b: &bridge::Bridge, game: &GameFile, wrote: &(dyn Fn(std::time::SystemTime) -> bool + Sync)) -> Result<usize, String> {
    let on_romm = unplaced::OnRomm::of(&core.library, game, held).await;
    let before = saves::LocalCopies::take(&game.save_dir);
    let aside = std::sync::atomic::AtomicBool::new(false);
    let n = bridge::collect_from(b, &game.save_dir, &game.path, wrote, &unplaced::noting(&|file, held| on_romm.asks(file, held), &aside))?;
    if aside.into_inner() {
        core.launcher.tell(&game.id, unplaced::kept_aside(&game.title));
    }
    before.back_up_replaced().map_err(|e| format!("the replaced save could not be backed up: {e}"))?;
    Ok(n)
}

/// A game was played at `at` (unix seconds), as its saves tell: "Last played" follows.
fn note_played(core: &Core, id: &str, at: i64) {
    // A file can be from the future when the clock was set back.
    let at = at.min(crate::romm::now());
    if core.launcher.records.get(id).last_played.is_some_and(|t| t >= at) {
        return;
    }
    match core.launcher.records.update(id, |r| r.played_at(at)) {
        Ok(true) => tell_games_changed(core.library.app()),
        Ok(false) => {}
        Err(e) => log::warn!("game {id}: could not note when it was played: {e}"),
    }
}

fn tell_games_changed(app: Option<&AppHandle>) {
    if let Some(app) = app {
        let _ = tauri::Emitter::emit(app, "games-changed", ());
    }
}

/// After a game: counts the time, brings its saves back and syncs them, frees the slot.
async fn finish(
    app: &AppHandle,
    game: &GameFile,
    m: &Manifest,
    emulator_saves: Option<&bridge::Bridge>,
    seconds: u64,
    ended: i64,
    failure: Option<String>,
    completion: SessionCompletion,
) {
    let launcher = app.state::<Launcher>();
    let failed = failure.is_some();
    let mut notes: Vec<String> = failure.into_iter().collect();
    if let Err(e) = launcher.records.update(&game.id, |r| r.add_session(seconds, ended)) {
        notes.push(format!("Play time was not saved: {e}"));
    }
    tell_games_changed(Some(app));
    if matches!(completion, SessionCompletion::ReturnedToApp | SessionCompletion::GameClosed) {
        // Noted at launch already; noted again in case that failed. Unless the game watch saw
        // it close, Android can't tell whether the game closed: its saves sync once they stop
        // changing, or on the next start or Play.
        quiet_sync::mark_pending(app, &game.id, ended - seconds as i64);
        let closed = matches!(completion, SessionCompletion::GameClosed);
        if app.state::<Library>().saves_on_romm() {
            notes.insert(0, if closed {
                format!("{} closed. Its saves are syncing with RomM.", game.title)
            } else {
                format!("Welcome back. {}'s saves will sync with RomM in a moment.", game.title)
            });
        }
        launcher.running().take();
        emit(app, &game.id, Stage::ReturnedToApp, Some(&m.name), (!notes.is_empty()).then(|| notes.join("\n")), Some(seconds / 60));
        quiet_sync::after_return(app.clone(), game.id.clone(), closed);
        return;
    }
    emit(app, &game.id, Stage::Syncing, Some(&m.name), None, None);
    // Files written from a little before the session started are this game's.
    let since = std::time::UNIX_EPOCH + std::time::Duration::from_secs((ended - seconds as i64 - 2).max(0) as u64);
    let collected = match emulator_saves {
        Some(b) => {
            let held = saves::SYNC_LOCK.lock().await;
            collect_saves(&Core::of(app), &held, b, game, &|t| t >= since).await
        }
        None => Ok(0),
    };
    if let Err(e) = crate::save_files::made(&game.save_dir, since) {
        log::warn!("game {}: could not note the saves it made: {e}", game.id);
    }
    match collected {
        // Anything the sync couldn't settle is asked about (`save-question`).
        Ok(_) => session::after_play(app, &game.id, saves::sync_game(&app.state::<Library>(), &game.id).await),
        // Uploading the old copy after collection failed could replace the newer save.
        Err(e) => notes.push(format!("Saves were not synced because they could not be collected: {e}")),
    }
    notes.extend(launcher.news(&game.id));
    if let Some(note) = crate::achievements::session_note(app, &game.id, ended - seconds as i64).await {
        notes.push(note);
    }
    launcher.running().take();
    emit(app, &game.id, if failed { Stage::Failed } else { Stage::Finished }, Some(&m.name), (!notes.is_empty()).then(|| notes.join("\n")), (!failed).then_some(seconds / 60));
}

/// Android: Romora came back to the front. This does not prove that the external game exited.
pub fn on_focus_changed(app: &AppHandle, focused: bool) {
    if !cfg!(target_os = "android") {
        return;
    }
    // The player may have signed in, or played a first game, since Romora started.
    if focused {
        let core = Core::of(app);
        tauri::async_runtime::spawn_blocking(move || crate::background::apply(&core));
    }
    // With two screens, a touch on Romora beside the running game gives it the focus too.
    #[cfg(target_os = "android")]
    if focused && app.state::<Launcher>().is_playing() && android::game_in_front() {
        return;
    }
    let returned = {
        let launcher = app.state::<Launcher>();
        let claim = android_focus_changed(&mut launcher.running(), focused);
        claim
    };
    let Some(returned) = returned else {
        // Not back from a game Romora started: one may have been played without it.
        if focused {
            outside_saves::check(app);
        }
        return;
    };
    session_ended(app, returned, SessionCompletion::ReturnedToApp);
}

/// Android: ends a session that Romora's return (or the game watch) claimed. The saves are
/// collected once they stop changing, or right away when the game closed (see quiet_sync).
fn session_ended(app: &AppHandle, returned: lifecycle::AndroidReturn, completion: SessionCompletion) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let lib = app.state::<Library>();
        let gone = |app: &AppHandle| {
            app.state::<Launcher>().running().take();
            #[cfg(target_os = "android")]
            game_watch::stop(&returned.game_id);
        };
        let Ok(game) = lib.game_file(&returned.game_id).await else { return gone(&app) };
        let choice = app.state::<Launcher>().records.get(&returned.game_id).choice;
        let Some(m) = choice.and_then(|c| manifest(&c).ok()) else { return gone(&app) };
        match completion {
            SessionCompletion::GameClosed => log::info!("game {}: closed while Romora was in the background", game.id),
            _ => log::info!("game {}: Romora is back (focus loss seen: {})", game.id, returned.observed_focus_loss),
        }
        finish(&app, &game, &m, None, returned.elapsed_seconds, crate::romm::now(), None, completion).await;
    });
}
