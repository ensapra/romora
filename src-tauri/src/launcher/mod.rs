//! Playing a game: pick the way to play, make sure it and the ROM are here, start it,
//! wait for it to close, then count the time played and sync the saves.
//!
//! - `spec`: what to run (pure, tested)
//! - `records`: chosen way to play and play time per game
//! - `bridge`: saves between the emulator's folder and the game's save folder
//! - `bundle`: the program inside a macOS `.app`
//! - `install`: waits for the ROM and app downloads
//! - `process`: starts the program or the Android intent

mod bridge;
mod bundle;
mod install;
mod process;
pub mod records;
mod spec;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::catalog::{self, Kind, Manifest};
use crate::config::BiosSource;
use crate::library::{GameFile, Library};
use crate::{autosetup, options, romm, saves, scores};

pub use records::Records;
#[cfg(test)]
pub use spec::arg_templates;

/// A game being played right now. One at a time.
struct Running {
    game_id: String,
    started: Instant,
}

pub struct Launcher {
    pub records: Records,
    running: Mutex<Option<Running>>,
}

impl Launcher {
    pub fn new(app: &AppHandle) -> Self {
        let data_dir = app.path().app_data_dir().expect("data dir");
        Self { records: Records::load(&data_dir), running: Mutex::new(None) }
    }

    fn running(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Where a game is on its way to being played, sent as `game-status` events.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Downloading the ROM or installing the recomp or emulator.
    Preparing,
    /// Pulling saves from RomM before the game starts.
    Syncing,
    Running,
    /// The game closed; play time counted and saves synced.
    Finished,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub id: String,
    pub stage: Stage,
    /// Name of the recomp or emulator.
    pub with: Option<String>,
    /// Something the player should know, e.g. a setup step or the error.
    pub message: Option<String>,
    /// Minutes counted for this session, when finished.
    pub minutes: Option<u64>,
    /// Set when the game failed because BIOS, firmware or key files are missing: what, and
    /// where they go (or that signing in to RomM again fixes it).
    pub missing_bios: Option<autosetup::MissingBios>,
}

fn emit(app: &AppHandle, id: &str, stage: Stage, with: Option<&str>, message: Option<String>, minutes: Option<u64>) {
    match &message {
        Some(m) => log::info!("game {id}: {stage:?} with {}: {m}", with.unwrap_or("-")),
        None => log::info!("game {id}: {stage:?} with {}", with.unwrap_or("-")),
    }
    let status = Status { id: id.into(), stage, with: with.map(str::to_string), message, minutes, missing_bios: None };
    let _ = app.emit("game-status", status);
}

/// Why a game did not start, with the folder to open when the player can fix it there.
#[derive(Debug)]
struct Failure {
    message: String,
    missing_bios: Option<autosetup::MissingBios>,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self { message, missing_bios: None }
    }
}

impl From<autosetup::MissingBios> for Failure {
    fn from(m: autosetup::MissingBios) -> Self {
        Self { message: m.message.clone(), missing_bios: Some(m) }
    }
}

fn emit_failure(app: &AppHandle, id: &str, f: Failure) {
    log::warn!("game {id} failed: {}", f.message);
    let status = Status {
        id: id.into(),
        stage: Stage::Failed,
        with: None,
        message: Some(f.message),
        minutes: None,
        missing_bios: f.missing_bios,
    };
    let _ = app.emit("game-status", status);
}

fn manifest(id: &str) -> Result<Manifest, String> {
    catalog::bundled().into_iter().find(|m| m.id == id).ok_or_else(|| format!("{id} is not in the catalog"))
}

/// The player's choice for this game when it can still play it here, else the top option.
async fn choose(app: &AppHandle, game: &GameFile, requested: Option<String>) -> Result<Manifest, String> {
    let ranked = scores::ranked(
        &app.state::<scores::Scores>(),
        options::Game { platform: game.platform.clone(), title: game.title.clone(), sha1: game.sha1.clone() },
    )
    .await;
    let saved = app.state::<Launcher>().records.get(&game.id).choice;
    let id = [requested, saved]
        .into_iter()
        .flatten()
        .find(|id| ranked.iter().any(|o| &o.id == id))
        .or_else(|| ranked.first().map(|o| o.id.clone()))
        .ok_or_else(|| format!("Nothing in the catalog plays {} games on this device yet", game.platform))?;
    manifest(&id)
}

/// Starts getting a game ready: remembers the chosen way to play, then downloads the ROM
/// and installs the recomp or emulator in the background. Called by the download picker.
#[tauri::command]
pub async fn prepare_game(app: AppHandle, id: String, option: Option<String>) -> Result<(), String> {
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
    // Android emulators are separate apps the player installs; only desktop builds are ours.
    if let Some(m) = chosen.filter(|_| !cfg!(target_os = "android")) {
        if install::installed(&app, &m.id).is_none() {
            crate::downloads::queue_app(&app, &m.id)?;
        }
    }
    Ok(())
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
    let catalog = catalog::bundled();
    let installed: Vec<String> = crate::apps::installed_apps(app.clone()).unwrap_or_default().into_iter().map(|i| i.id).collect();
    app.state::<Launcher>()
        .records
        .choices()
        .into_iter()
        .filter_map(|(game, option)| {
            let m = catalog.iter().find(|m| m.id == option)?;
            // Android emulators are separate apps the player installs, so there is nothing to wait for.
            let installed = cfg!(target_os = "android") || installed.contains(&option);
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

/// The game being played, if any.
#[tauri::command]
pub fn running_game(launcher: State<'_, Launcher>) -> Option<String> {
    launcher.running().as_ref().map(|r| r.game_id.clone())
}

/// Plays a game with the chosen (or best) recomp or emulator. Returns at once; progress
/// arrives as `game-status` events.
#[tauri::command]
pub async fn play_game(app: AppHandle, id: String, option: Option<String>) -> Result<(), String> {
    {
        let launcher = app.state::<Launcher>();
        let mut running = launcher.running();
        if let Some(r) = running.as_ref() {
            return Err(if r.game_id == id { "This game is already running".into() } else { "Another game is still running".into() });
        }
        // Hold the slot while preparing so a second press does not start it twice.
        *running = Some(Running { game_id: id.clone(), started: Instant::now() });
    }
    tauri::async_runtime::spawn(async move {
        if let Err(e) = play(&app, &id, option).await {
            app.state::<Launcher>().running().take();
            emit_failure(&app, &id, e);
        }
    });
    Ok(())
}

async fn play(app: &AppHandle, id: &str, option: Option<String>) -> Result<(), Failure> {
    let lib = app.state::<Library>();
    let mut game = lib.game_file(id).await?;
    let m = choose(app, &game, option).await?;
    let name = Some(m.name.as_str());
    let platform = catalog::current_platform();
    let build = m.build_for(platform).cloned().ok_or_else(|| format!("{} has no build for this device", m.name))?;

    emit(app, id, Stage::Preparing, name, None, None);
    install::ensure_rom(app, &game).await?;
    game.downloaded = true;
    let install_path = if cfg!(target_os = "android") { Default::default() } else { install::ensure_app(app, &m.id).await? };
    let install_dir = if install_path.is_file() { install_path.parent().unwrap_or(Path::new("")).to_path_buf() } else { install_path.clone() };
    app.state::<Launcher>().records.update(id, |r| r.choice = Some(m.id.clone()))?;

    emit(app, id, Stage::Syncing, name, None, None);
    let mut notes = Vec::new();
    if let Err(e) = saves::sync_game(app, id).await {
        notes.push(format!("Saves were not synced before playing: {e}"));
    }
    std::fs::create_dir_all(&game.save_dir).map_err(|e| format!("Could not create the save folder: {e}"))?;
    let emulator_saves = bridge::folder(&m.saves, platform, &bridge::Where { install: &install_dir, rom: &game.path });
    if let Some(dir) = &emulator_saves {
        bridge::put_in_place(&game.save_dir, dir, &game.path)?;
    }

    let values = spec::Placeholders { rom: game.path.clone(), saves: game.save_dir.clone(), install: install_dir.clone(), rom_uri: None };
    let window = lib.settings().window_mode;
    let args = spec::args(&build, m.kind, window, &values);
    if m.kind == Kind::Port && !args.iter().any(|a| a.contains(&*game.path.to_string_lossy())) && !build.rom_beside_executable {
        notes.push(format!("The first time, {} asks for your ROM. It is at {}", m.name, game.path.display()));
    }
    let started_unix = crate::romm::now();
    let started = Instant::now();
    if let Some(r) = app.state::<Launcher>().running().as_mut() {
        r.started = started;
    }

    #[cfg(target_os = "android")]
    {
        let android = build.android.as_ref().ok_or_else(|| format!("Romora does not know how to start {} on Android yet", m.name))?;
        let mut values = values;
        values.rom_uri = Some(process::content_uri(&game.path)?);
        process::start_intent(&spec::intent(android, &values))?;
        emit(app, id, Stage::Running, name, (!notes.is_empty()).then(|| notes.join("\n")), None);
        // `on_focus` finishes the session when the player comes back to Romora.
        let _ = (started_unix, emulator_saves);
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    {
        let program = spec::resolve_program(&install_path, &build, &m.id, &m.name)?;
        if build.rom_beside_executable {
            let beside = program.parent().unwrap_or(&install_dir).join(game.path.file_name().unwrap_or_default());
            if !beside.exists() {
                std::fs::copy(&game.path, &beside).map_err(|e| format!("Could not put the ROM next to {}: {e}", m.name))?;
            }
        }
        let (env, args) = set_up(app, &m, &game, &program, &install_dir, &spec::arg_templates(&build, m.kind, window)).await?;
        let cwd = program.parent().unwrap_or(&install_dir).to_path_buf();
        let cmd = spec::Command { program, args, cwd, env };
        emit(app, id, Stage::Running, name, (!notes.is_empty()).then(|| notes.join("\n")), None);
        let status = tauri::async_runtime::spawn_blocking(move || process::run_and_wait(&cmd))
            .await
            .map_err(|e| e.to_string())??;
        let seconds = started.elapsed().as_secs();
        if !status.success() && seconds < records::Record::MIN_SESSION_SECS {
            app.state::<Launcher>().running().take();
            return Err(format!("{} closed straight away ({status}). Try another way to play from the game's info.", m.name).into());
        }
        finish(app, &game, &m, emulator_saves.as_deref(), seconds, started_unix + seconds as i64).await;
        Ok(())
    }
}

/// Makes sure the BIOS, firmware and key files an emulator needs for a console are in the
/// console's BIOS folder, fetching what RomM has when the BIOS source is RomM. Offline or
/// without RomM, the files already there have to do.
async fn ensure_bios(app: &AppHandle, m: &Manifest, system: &str) -> Result<(), autosetup::MissingBios> {
    if !autosetup::uses_bios(m, system) {
        return Ok(());
    }
    let lib = app.state::<Library>();
    let dir = lib.bios_dir(system);
    let mut not_allowed = false;
    if lib.bios_source() == BiosSource::Romm {
        if let Ok(auth) = lib.romm_auth().await {
            match autosetup::firmware::sync(&auth, system, &dir).await {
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
    use tauri_plugin_opener::OpenerExt;
    let dir = app.state::<Library>().bios_dir(&system);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// After a game: counts the time, brings its saves back and syncs them, frees the slot.
async fn finish(app: &AppHandle, game: &GameFile, m: &Manifest, emulator_saves: Option<&Path>, seconds: u64, ended: i64) {
    let launcher = app.state::<Launcher>();
    let mut notes = Vec::new();
    if let Err(e) = launcher.records.update(&game.id, |r| r.add_session(seconds, ended)) {
        notes.push(format!("Play time was not saved: {e}"));
    }
    emit(app, &game.id, Stage::Syncing, Some(&m.name), None, None);
    if let Some(dir) = emulator_saves {
        if let Err(e) = bridge::collect(dir, &game.save_dir, &game.path) {
            notes.push(e);
        }
    }
    if let Err(e) = saves::sync_game(app, &game.id).await {
        notes.push(format!("Saves were not synced: {e}"));
    }
    if let Some(note) = crate::achievements::session_note(app, &game.id, ended - seconds as i64).await {
        notes.push(note);
    }
    launcher.running().take();
    emit(app, &game.id, Stage::Finished, Some(&m.name), (!notes.is_empty()).then(|| notes.join("\n")), Some(seconds / 60));
}

/// Android: Romora came back to the front, so the game handed to another app is over.
pub fn on_focus(app: &AppHandle) {
    if !cfg!(target_os = "android") {
        return;
    }
    let (game_id, seconds) = {
        let launcher = app.state::<Launcher>();
        let running = launcher.running();
        match running.as_ref() {
            // Ignore the focus changes while the other app opens.
            Some(r) if r.started.elapsed().as_secs() >= 5 => (r.game_id.clone(), r.started.elapsed().as_secs()),
            _ => return,
        }
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let lib = app.state::<Library>();
        let Ok(game) = lib.game_file(&game_id).await else {
            app.state::<Launcher>().running().take();
            return;
        };
        let choice = app.state::<Launcher>().records.get(&game_id).choice;
        let Some(m) = choice.and_then(|c| manifest(&c).ok()) else {
            app.state::<Launcher>().running().take();
            return;
        };
        let rom = game.path.clone();
        let emulator_saves = bridge::folder(&m.saves, catalog::current_platform(), &bridge::Where { install: Path::new(""), rom: &rom });
        finish(&app, &game, &m, emulator_saves.as_deref(), seconds, crate::romm::now()).await;
    });
}
