//! Android: after an external game, its saves are synced quietly.
//!
//! A game is marked "saves pending" (in `play.json`) as soon as Android accepts its launch,
//! and stays marked until its saves synced, so a Romora that Android closed during play, or a
//! sync that failed, is caught up on the next app start (`on_start`, straight away) and before
//! the next Play of that game. When Romora sees the game close (`game_watch`: Usage access, or
//! a Handoff close notice), it syncs right away. Otherwise, back in
//! Romora, it waits until the game's save files stop changing, then collects and syncs them.
//! Uploads keep a backup of the RomM copy they replace.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

use super::records::Record;
use super::save_folder::{self, Located};
use super::status::{emit, Stage};
use super::{manifest, session, Launcher};
use crate::background::Core;
use crate::catalog::Manifest;
use crate::handoff::saves::{Collected, GameSaves};
use crate::library::{GameFile, Library};
use crate::saves;

/// How long the save files must stay unchanged before Romora treats them as written.
pub(super) const STABLE: Duration = Duration::from_secs(45);
const TICK: Duration = Duration::from_secs(10);
/// How often a Handoff game that answered "busy" (still open) is asked again.
const RETRY: Duration = Duration::from_secs(60);
/// After this, stop watching; the next app start or Play of the game picks it up.
const GIVE_UP: Duration = Duration::from_secs(30 * 60);

/// What the save files look like now: newest change, how many, total size. Any write
/// changes at least one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Fingerprint {
    newest: Option<SystemTime>,
    files: usize,
    bytes: u64,
}

fn fingerprint(dirs: &[&Path]) -> Fingerprint {
    fn walk(dir: &Path, depth: u8, out: &mut Fingerprint) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                // Romora's own sync state and backups aren't the game's writes.
                if depth > 0 && e.file_name() != ".romora" {
                    walk(&e.path(), depth - 1, out);
                }
            } else {
                out.files += 1;
                out.bytes += meta.len();
                out.newest = out.newest.max(meta.modified().ok());
            }
        }
    }
    let mut out = Fingerprint::default();
    for dir in dirs {
        walk(dir, 4, &mut out);
    }
    out
}

/// Where the game's emulator keeps its saves on this device, as at launch. Saves in the app's
/// own storage are pulled into Romora's copy first, so call it again to see newer ones.
fn emulator_saves(core: &Core, game: &GameFile) -> Result<Located, String> {
    let Some(choice) = core.launcher.records.get(&game.id).waiting_in() else { return Ok(Located::Nowhere) };
    save_folder::locate(&core.library, &manifest(&choice)?, game, None)
}

/// Marks a game's saves as waiting for a sync. `since`: unix seconds the session started.
/// Saves already waiting keep their earlier start, so their files are still collected.
/// Returns the record as it was before, for [`restore_pending`].
pub(super) fn mark_pending(app: &AppHandle, game_id: &str, since: i64) -> Record {
    let before = app.state::<Launcher>().records.get(game_id);
    if let Err(e) = app.state::<Launcher>().records.update(game_id, |r| r.wait_for_saves(since)) {
        log::warn!("game {game_id}: could not note pending saves: {e}");
    }
    before
}

/// Puts back what [`mark_pending`] replaced, when the game didn't start after all.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(super) fn restore_pending(app: &AppHandle, game_id: &str, before: Record) {
    let back = |r: &mut Record| (r.pending_sync, r.pending_sessions, r.pending_in) = (before.pending_sync, before.pending_sessions, before.pending_in);
    if let Err(e) = app.state::<Launcher>().records.update(game_id, back) {
        log::warn!("game {game_id}: could not restore its pending saves: {e}");
    }
}

/// How a quiet sync went.
#[derive(Debug)]
pub(super) enum Settled {
    /// Synced (or nothing was waiting), with what the sync did; it may hold questions for
    /// the player, such as a conflict.
    Synced(saves::Report),
    /// The game answered "busy" (Handoff): it is still running, maybe in the background.
    /// The saves stay waiting and nothing changed.
    StillOpen,
    /// What the save folder has synced, but the emulator's own saves are out of reach until the
    /// player does something. They stay waiting.
    OutOfReach(saves::Report),
}

/// What became of the saves a session left in the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Waiting {
    /// They are in the game's save folder; or there are none, or never will be.
    Collected,
    /// The game says it is still open.
    StillOpen,
    /// Romora can't see them until the player does something, which this tells them.
    Locked(String),
    /// The program has no save folder yet, and the save Romora holds was never in it.
    NoFolder,
}

/// Collects the emulator's saves and syncs them with RomM, if the game has saves waiting.
/// Clears the mark only when everything went through; an error means the saves are still
/// waiting.
pub(super) async fn settle(app: &AppHandle, game_id: &str) -> Result<Settled, String> {
    settle_in(&Core::of(app), game_id).await
}

/// [`settle`], with or without Romora's window.
async fn settle_in(core: &Core, game_id: &str) -> Result<Settled, String> {
    let launcher = &core.launcher;
    if launcher.records.get(game_id).pending_sync.is_none() {
        return Ok(Settled::Synced(saves::Report::default()));
    }
    let waiting = collect_in(core, game_id).await?;
    if waiting == Waiting::StillOpen {
        return Ok(Settled::StillOpen);
    }
    let report = saves::sync_game(&core.library, game_id).await?;
    if let Some(e) = report.errors.first() {
        return Err(e.clone());
    }
    if waiting != Waiting::Collected {
        return Ok(Settled::OutOfReach(report));
    }
    launcher.records.update(game_id, |r| r.saves_are_back())?;
    Ok(Settled::Synced(report))
}

/// Brings waiting saves from the emulator to the game's save folder, without syncing them:
/// they stay marked as waiting.
pub(crate) async fn collect_waiting(app: &AppHandle, game_id: &str) -> Result<Waiting, String> {
    collect_in(&Core::of(app), game_id).await
}

async fn collect_in(core: &Core, game_id: &str) -> Result<Waiting, String> {
    // Never in the middle of a sync, or of a change of playthrough.
    let held = saves::SYNC_LOCK.lock().await;
    let record = core.launcher.records.get(game_id);
    let Some(since) = record.pending_sync else { return Ok(Waiting::Collected) };
    let game = core.library.game_file(game_id).await?;
    // A game with Handoff saves exports them itself; else the emulator's folder is read.
    let Some(app) = core.library.app() else {
        // Asking such a game takes the window: its saves wait until Romora opens.
        let program = record.waiting_in().map(|id| manifest(&id)).transpose()?;
        if program.map_or(Ok(false), |m| super::handoff::keeps_saves(&core.library, &m))? {
            return Ok(Waiting::StillOpen);
        }
        return collect_from_folder(core, &held, &game, &record, since).await;
    };
    if let Some((found, saves)) = handoff_saves(app, &game).await {
        let collected = found.collect(app, &held, &game, &saves).await.map_err(|e| format!("Saves could not be collected: {e}"))?;
        return Ok(if collected == Collected::Busy { Waiting::StillOpen } else { Waiting::Collected });
    }
    collect_from_folder(core, &held, &game, &record, since).await
}

async fn collect_from_folder(core: &Core, held: &saves::SyncHeld, game: &GameFile, record: &Record, since: i64) -> Result<Waiting, String> {
    match emulator_saves(core, game)? {
        Located::At(folder) => {
            let since = UNIX_EPOCH + Duration::from_secs((since - 2).max(0) as u64);
            for place in folder.played_in(game, &|t| record.wrote(t))? {
                super::collect_saves(core, held, &place.bridge, game, &|t| record.wrote(t)).await.map_err(|e| format!("Saves could not be collected: {e}"))?;
            }
            crate::save_files::made(&game.save_dir, since)?;
            // Android may have closed Romora before it saw the session end.
            let files: Vec<PathBuf> = saves::local_files(&game.save_dir).into_values().collect();
            let made = saves::made_at(&core.library.folder(crate::storage::Place::Saves), &files).into_values();
            if let Some(at) = made.filter(|&at| record.wrote(UNIX_EPOCH + Duration::from_secs(at.max(0) as u64))).max() {
                super::note_played(core, &game.id, at);
            }
        }
        Located::NotYet(why) => return Ok(Waiting::Locked(why)),
        // The save the game may make there later isn't progress on the one Romora holds.
        Located::NoFolderYet(_) if saves::has_save(&game.save_dir) => return Ok(Waiting::NoFolder),
        Located::NoFolderYet(_) | Located::Foreign(_) | Located::Nowhere => {}
    }
    Ok(Waiting::Collected)
}

/// The games with saves waiting in one app, and what can be done about them. A trait so the steps
/// before a launch and before an uninstall can be tested without an app.
#[allow(async_fn_in_trait)]
trait Neighbours {
    /// Each with its title (an error: see [`gone`]).
    async fn waiting(&self) -> Result<Vec<(String, Result<String, String>)>, String>;
    /// See [`collect_waiting`].
    async fn collect(&self, game: &str) -> Result<Waiting, String>;
    /// See [`Record::stop_waiting_from`].
    fn stop_waiting(&self, game: &str) -> Result<(), String>;
    /// See [`sync_collected`].
    fn sync(&self, game: String, done: bool);
}

/// The games waiting in the app of catalog entry `id`.
struct InApp<'a> {
    app: &'a AppHandle,
    id: &'a str,
}

impl Neighbours for InApp<'_> {
    async fn waiting(&self) -> Result<Vec<(String, Result<String, String>)>, String> {
        waiting_in(self.app, self.id).await
    }

    async fn collect(&self, game: &str) -> Result<Waiting, String> {
        collect_waiting(self.app, game).await
    }

    fn stop_waiting(&self, game: &str) -> Result<(), String> {
        self.app.state::<Launcher>().records.update(game, |r| r.stop_waiting_from(crate::romm::now()))
    }

    fn sync(&self, game: String, done: bool) {
        sync_collected(self.app, game, done);
    }
}

/// Before another game starts in the app the saves of `game_id`'s neighbours are still in: brings
/// those back. What is written from now on is only the new game's. Returns what the player has
/// to know.
pub(super) async fn make_way(app: &AppHandle, m: &Manifest, game_id: &str) -> Result<Vec<String>, String> {
    make_way_in(&InApp { app, id: &m.id }, &m.name, game_id).await
}

async fn make_way_in(app: &impl Neighbours, program: &str, game_id: &str) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    for (id, title) in app.waiting().await?.into_iter().filter(|(id, _)| id != game_id) {
        // Not in the library (now): there is nowhere to bring them back to yet.
        let collected = match &title {
            Ok(_) => app.collect(&id).await,
            Err(_) => Ok(Waiting::StillOpen),
        };
        // Also when they couldn't come back: they stay waiting, and its sessions end here.
        app.stop_waiting(&id)?;
        match collected {
            Ok(Waiting::StillOpen) => {}
            // On its own: a question or a failure about the other game's saves doesn't stop this one.
            Ok(waiting) => app.sync(id, waiting == Waiting::Collected),
            // One that can never be collected (too large) must not keep every other game from starting.
            Err(e) => {
                log::warn!("game {id}: its saves stay waiting: {e}");
                notes.push(format!("{}'s last saves are still in {program} and not in Romora: {e}. Romora tries again later.", title.unwrap_or_default()));
            }
        }
    }
    Ok(notes)
}

/// Before the app of catalog entry `id` is uninstalled, with everything in it: brings back the
/// saves its games left waiting. An error says which would be lost. `locked_too`: also when
/// Romora can't see them. `anyway`: the player accepted that, so what can't come back is left.
/// Returns the games with nothing left to wait for once the app is gone, for [`after_uninstall`].
pub(crate) async fn collect_before_uninstall(app: &AppHandle, id: &str, locked_too: bool, anyway: bool) -> Result<Vec<String>, String> {
    before_uninstall(&InApp { app, id }, locked_too, anyway).await
}

async fn before_uninstall(app: &impl Neighbours, locked_too: bool, anyway: bool) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    let waiting = match app.waiting().await {
        Err(e) if anyway => {
            log::warn!("uninstalling without knowing whose saves are waiting: {e}");
            return Ok(done);
        }
        waiting => waiting?,
    };
    for (game, title) in waiting {
        let lost = match title {
            Err(e) if gone(&e) => continue,
            Err(e) => Some(format!("A game's last saves are still in it, and uninstalling deletes them. Romora can't look that game up now: {e}")),
            Ok(title) => match app.collect(&game).await {
                Ok(Waiting::StillOpen) => Some("Close the game, then try again.".to_string()),
                Ok(Waiting::Locked(why)) if locked_too => Some(why),
                Ok(_) => None,
                Err(e) => Some(e),
            }
            .map(|why| format!("{title}'s last saves are still in it, and uninstalling deletes them. {why}")),
        };
        match lost {
            Some(why) if !anyway => return Err(why),
            Some(why) => log::warn!("game {game}: uninstalling anyway: {why}"),
            None => {}
        }
        done.push(game);
    }
    Ok(done)
}

/// The app is gone: what `games` saved in it is in their save folders (or lost with it, as the
/// player chose), and only has to sync.
pub(crate) fn after_uninstall(app: &AppHandle, games: Vec<String>) {
    for id in games {
        sync_collected(app, id, true);
    }
}

/// Syncs a game whose waiting saves are in its save folder already. `done`: that was all of them.
fn sync_collected(app: &AppHandle, id: String, done: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let synced = match saves::sync_game(&app.state::<Library>(), &id).await {
            Ok(r) if !r.errors.is_empty() => Err(r.errors[0].clone()),
            Ok(r) => match app.state::<Launcher>().records.update(&id, |rec| if done { rec.saves_are_back() }) {
                Ok(()) => Ok(if done { Settled::Synced(r) } else { Settled::OutOfReach(r) }),
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        };
        report(&app, &id, synced);
    });
}

/// The games with saves waiting in the app that catalog entry `id` plays with, each with its
/// title (an error: see [`gone`]). Two entries can be the same Android app.
async fn waiting_in(app: &AppHandle, id: &str) -> Result<Vec<(String, Result<String, String>)>, String> {
    let waiting = app.state::<Launcher>().records.waiting();
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let handle = app.clone();
    let apps = tauri::async_runtime::spawn_blocking(move || crate::apps::installed_apps(handle)).await.map_err(|e| e.to_string())??;
    let mut out = Vec::new();
    for (game, _) in waiting.into_iter().filter(|(_, choice)| same_app(&apps, choice, id)) {
        let title = app.state::<Library>().game_file(&game).await.map(|file| file.title);
        out.push((game, title));
    }
    Ok(out)
}

/// Whether the library says a game isn't in it any more, rather than that it can't tell now
/// (RomM out of reach before its list was ever saved).
fn gone(error: &str) -> bool {
    error.starts_with("unknown game")
}

/// Whether catalog entries `a` and `b` are the same installed app.
fn same_app(apps: &[crate::apps::Installed], a: &str, b: &str) -> bool {
    let package = |id: &str| apps.iter().find(|i| i.id == id).map(|i| i.package.as_str()).filter(|p| !p.is_empty());
    a == b || package(a).is_some_and(|p| package(b) == Some(p))
}

/// The game's Handoff saves, for the way to play it was last played with.
async fn handoff_saves(app: &AppHandle, game: &GameFile) -> Option<(super::handoff::Found, GameSaves)> {
    let choice = app.state::<Launcher>().records.get(&game.id).waiting_in()?;
    let m = manifest(&choice).ok()?;
    super::handoff::saves_for(app, &m, game).await
}

/// Tells the UI how a quiet sync went, without touching what's playing. A game still open
/// says nothing: its saves sync once it closes, on the next start, or before the next Play.
fn report(app: &AppHandle, game_id: &str, outcome: Result<Settled, String>) {
    match outcome {
        Ok(Settled::Synced(report)) => {
            let undecided = undecided(&report);
            session::after_play(app, game_id, Ok(report));
            match undecided {
                true => emit(app, game_id, Stage::SavesNotSynced, None, None, None),
                false => emit(app, game_id, Stage::SavesSynced, None, app.state::<Launcher>().news(game_id), None),
            }
        }
        Ok(Settled::StillOpen) => log::info!("game {game_id}: still open; saves sync later"),
        Ok(Settled::OutOfReach(report)) => {
            log::info!("game {game_id}: its saves are out of reach; they sync once they can be read");
            session::after_play(app, game_id, Ok(report));
        }
        Err(e) => {
            session::after_play(app, game_id, Err(e.clone()));
            emit(app, game_id, Stage::SavesNotSynced, None, Some(e), None);
        }
    }
}

/// After returning from the game: syncs once its save files stop changing, or right away
/// when the game closed (`closed`: the game watch saw it close; or a Handoff game says so).
/// A Handoff game that is still open ("busy") is asked again every `RETRY` until `GIVE_UP`.
/// The game watch's service stops once this is done, whatever the outcome.
pub(super) fn after_return(app: AppHandle, game_id: String, closed: bool) {
    tauri::async_runtime::spawn(async move {
        watch_saves(app.clone(), game_id.clone(), closed).await;
        #[cfg(target_os = "android")]
        super::game_watch::stop(&game_id);
    });
}

async fn watch_saves(app: AppHandle, game_id: String, mut closed_now: bool) {
    let Ok(game) = app.state::<Library>().game_file(&game_id).await else { return };
    let handoff = handoff_saves(&app, &game).await;
    let core = Core::of(&app);
    let mut dirs: Vec<PathBuf> = match emulator_saves(&core, &game) {
        Ok(Located::At(folder)) => folder.places.into_iter().map(|p| p.bridge.dir).collect(),
        Ok(_) => Vec::new(),
        Err(e) => return report(&app, &game_id, Err(e)),
    };
    dirs.push(game.save_dir.clone());
    let look = || fingerprint(&dirs.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    let start = std::time::Instant::now();
    let mut last = look();
    let mut quiet_since = std::time::Instant::now();
    let mut wait = STABLE;
    loop {
        tokio::time::sleep(TICK).await;
        // Playing again (this game or another): that launch syncs what's waiting first.
        if app.state::<Launcher>().is_playing() || app.state::<Launcher>().records.get(&game_id).pending_sync.is_none() {
            return;
        }
        let closed = std::mem::take(&mut closed_now)
            || match &handoff {
                Some((found, _)) => found.closed(&app).await,
                None => false,
            };
        // A provider snapshot must be refreshed before looking for stability; otherwise
        // changes made by the game in the background would be invisible here.
        if let Err(e) = emulator_saves(&core, &game) {
            return report(&app, &game_id, Err(e));
        }
        let now = look();
        if now != last {
            last = now;
            quiet_since = std::time::Instant::now();
        }
        if closed || quiet_since.elapsed() >= wait {
            match settle(&app, &game_id).await {
                Ok(Settled::StillOpen) => {
                    quiet_since = std::time::Instant::now();
                    wait = RETRY;
                }
                outcome => return report(&app, &game_id, outcome),
            }
        }
        if start.elapsed() >= GIVE_UP {
            log::info!("game {game_id}: saves not settled yet; syncing on the next start or Play");
            return;
        }
    }
}

/// On app start: syncs every game whose saves were left waiting last time, then looks for saves
/// made without Romora.
pub fn on_start(app: &AppHandle) {
    let pending = app.state::<Launcher>().records.pending_syncs();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for id in pending {
            // Still open in the record: Android closed Romora during play, so it never saw the end.
            let core = Core::of(&app);
            if let Some((started, None)) = core.launcher.records.get(&id).pending_sessions.last() {
                super::note_played(&core, &id, *started);
            }
            report(&app, &id, settle(&app, &id).await);
        }
        super::outside_saves::check(&app);
    });
}

/// Syncs a game's waiting saves without the player having just played it: a failure (RomM out of
/// reach) only shows on the game, and is tried again at the next look (`outside_saves`).
/// Returns whether the player has to decide something and there is no window to ask in; the
/// saves then stay waiting, so Romora asks when it opens.
pub(super) async fn settle_later(core: &Core, game_id: &str) -> bool {
    let settled = settle_in(core, game_id).await;
    match (core.library.app(), settled) {
        (Some(app), Err(e)) => emit(app, game_id, Stage::SavesNotSynced, None, Some(e), None),
        (Some(app), settled) => report(app, game_id, settled),
        (None, Err(e)) => log::info!("game {game_id}: its saves stay waiting: {e}"),
        (None, Ok(Settled::Synced(r) | Settled::OutOfReach(r))) if undecided(&r) => {
            let now = crate::romm::now();
            let waiting = core.launcher.records.update(game_id, |r| r.wait_for_ended_session(now));
            if let Err(e) = waiting {
                log::warn!("game {game_id}: could not note that its saves need the player: {e}");
            }
            return true;
        }
        (None, Ok(settled)) => log::info!("game {game_id}: synced in the background: {settled:?}"),
    }
    false
}

/// Syncs what a game has saved so far, when the device is locked in it: the player may go on, so
/// its saves stay waiting and anything to decide is asked once it closes.
#[cfg(target_os = "android")]
pub(super) async fn sync_while_open(core: &Core, game_id: &str) {
    let synced = match collect_in(core, game_id).await {
        Ok(Waiting::Collected) => saves::sync_game(&core.library, game_id).await,
        Ok(waiting) => return log::info!("game {game_id}: not synced on lock: {waiting:?}"),
        Err(e) => Err(e),
    };
    match synced {
        Ok(report) => log::info!("game {game_id}: synced on lock: {report:?}"),
        Err(e) => log::info!("game {game_id}: not synced on lock: {e}"),
    }
}

/// Whether a sync left something only the player can decide.
fn undecided(report: &saves::Report) -> bool {
    !report.conflicts.is_empty() || !report.gone_from_romm.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app with waiting games: their real records, and what collecting each one says.
    struct FakeApp {
        records: super::super::records::Records,
        collected: Vec<(&'static str, Result<Waiting, String>)>,
        synced: std::cell::RefCell<Vec<(String, bool)>>,
    }

    impl FakeApp {
        fn new(name: &str, collected: Vec<(&'static str, Result<Waiting, String>)>) -> Self {
            let dir = std::env::temp_dir().join(format!("romora-neighbours-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let records = super::super::records::Records::load(&dir);
            for (game, _) in &collected {
                records.update(game, |r| r.wait_for_saves(1000)).unwrap();
            }
            Self { records, collected, synced: Default::default() }
        }
    }

    impl Neighbours for FakeApp {
        async fn waiting(&self) -> Result<Vec<(String, Result<String, String>)>, String> {
            let title = |g: &str| if g == "gone" { Err(format!("unknown game {g}")) } else if g == "offline" { Err("Could not reach RomM".into()) } else { Ok(g.to_uppercase()) };
            Ok(self.collected.iter().map(|(g, _)| (g.to_string(), title(g))).collect())
        }

        async fn collect(&self, game: &str) -> Result<Waiting, String> {
            self.collected.iter().find(|(g, _)| *g == game).unwrap().1.clone()
        }

        fn stop_waiting(&self, game: &str) -> Result<(), String> {
            self.records.update(game, |r| r.stop_waiting_from(2000))
        }

        fn sync(&self, game: String, done: bool) {
            self.synced.borrow_mut().push((game, done));
        }
    }

    fn block<T>(f: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(f)
    }

    #[test]
    fn games_waiting_in_the_app_make_way_for_the_one_starting() {
        let too_large = || Err("a.bin makes the saves too large to sync".to_string());
        let app = FakeApp::new("way", vec![("big", too_large()), ("ok", Ok(Waiting::Collected)), ("locked", Ok(Waiting::Locked("why".into()))), ("open", Ok(Waiting::StillOpen)), ("me", too_large())]);
        // One that can never be collected is told about; the game starts and the rest come back.
        let notes = block(make_way_in(&app, "PPSSPP", "me")).unwrap();
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("BIG") && notes[0].contains("too large"), "{notes:?}");
        assert_eq!(*app.synced.borrow(), [("ok".to_string(), true), ("locked".to_string(), false)]);
        let later = UNIX_EPOCH + Duration::from_secs(3000);
        for game in ["big", "ok", "locked", "open"] {
            let r = app.records.get(game);
            assert!(r.pending_sync.is_some() && !r.wrote(later), "{game}: still waiting, without the next game's saves");
        }
        assert!(app.records.get("me").wrote(later), "the one starting goes on");
    }

    #[test]
    fn an_app_goes_only_once_its_saves_are_back_or_the_player_gives_them_up() {
        let left = |name: &str, collected, locked_too, anyway| block(before_uninstall(&FakeApp::new(name, collected), locked_too, anyway));
        let failed = || Err("a.bin makes the saves too large to sync".to_string());
        assert_eq!(left("u1", vec![("ok", Ok(Waiting::Collected)), ("none", Ok(Waiting::NoFolder)), ("gone", failed())], true, false).unwrap(), ["ok", "none"]);
        for (n, (game, why)) in [("big", failed()), ("open", Ok(Waiting::StillOpen)), ("locked", Ok(Waiting::Locked("Allow it".into()))), ("offline", Ok(Waiting::Collected))].into_iter().enumerate() {
            let all = || vec![(game, why.clone()), ("ok", Ok(Waiting::Collected))];
            let said = left(&format!("u2{n}"), all(), true, false).unwrap_err();
            assert!(said.contains("deletes them"), "{said}");
            // Told so and still wanted: the others come back all the same.
            assert_eq!(left(&format!("u3{n}"), all(), true, true).unwrap(), [game, "ok"]);
        }
        assert!(left("u4", vec![("locked", Ok(Waiting::Locked("why".into())))], false, false).is_ok(), "the reinstall question said so already");
    }

    #[test]
    fn two_entries_can_be_one_app() {
        let app = |id: &str, package: &str| crate::apps::Installed { package: package.into(), ..crate::apps::Installed::new(id, "1") };
        let apps = [app("ppsspp", "org.ppsspp"), app("ppsspp-android", "org.ppsspp"), app("eden", "dev.eden"), app("a", ""), app("b", "")];
        assert!(same_app(&apps, "ppsspp", "ppsspp-android") && same_app(&apps, "gone", "gone"));
        assert!(!same_app(&apps, "ppsspp", "eden") && !same_app(&apps, "a", "b") && !same_app(&apps, "gone", "eden"));
    }

    #[test]
    fn a_game_that_cannot_be_looked_up_now_is_not_gone() {
        assert!(gone("unknown game romm:7"));
        assert!(!gone("Could not reach https://romm.example: timed out"), "its saves would be uninstalled with the app");
    }

    #[test]
    fn fingerprint_sees_new_and_changed_saves_but_not_romora_state() {
        let d = std::env::temp_dir().join(format!("romora-quiet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".romora/backups")).unwrap();
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let before = fingerprint(&[&d]);
        std::fs::write(d.join(".romora/backups/x"), b"backup").unwrap();
        assert_eq!(fingerprint(&[&d]), before);
        std::fs::write(d.join("sub/Game.sav"), b"1").unwrap();
        let one = fingerprint(&[&d]);
        assert_ne!(one, before);
        std::fs::write(d.join("sub/Game.sav"), b"12").unwrap();
        assert_ne!(fingerprint(&[&d]), one);
        std::fs::remove_dir_all(d).ok();
    }
}
