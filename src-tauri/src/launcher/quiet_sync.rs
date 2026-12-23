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
use crate::catalog::Manifest;
use crate::handoff::saves::{Collected, GameSaves};
use crate::library::{GameFile, Library};
use crate::saves;

/// How long the save files must stay unchanged before Romora treats them as written.
const STABLE: Duration = Duration::from_secs(45);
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
fn emulator_saves(app: &AppHandle, game: &GameFile) -> Result<Located, String> {
    let Some(choice) = app.state::<Launcher>().records.get(&game.id).waiting_in() else { return Ok(Located::Nowhere) };
    save_folder::locate(app, &manifest(&choice)?, game, false)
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
    let launcher = app.state::<Launcher>();
    if launcher.records.get(game_id).pending_sync.is_none() {
        return Ok(Settled::Synced(saves::Report::default()));
    }
    let waiting = collect_waiting(app, game_id).await?;
    if waiting == Waiting::StillOpen {
        return Ok(Settled::StillOpen);
    }
    let report = saves::sync_game(app, game_id).await?;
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
    // Never in the middle of a sync, or of a change of playthrough.
    let _guard = saves::SYNC_LOCK.lock().await;
    let record = app.state::<Launcher>().records.get(game_id);
    let Some(since) = record.pending_sync else { return Ok(Waiting::Collected) };
    let game = app.state::<Library>().game_file(game_id).await?;
    // A game with Handoff saves exports them itself; else the emulator's folder is read.
    if let Some((found, saves)) = handoff_saves(app, &game).await {
        let collected = found.collect(app, &game, &saves).await.map_err(|e| format!("Saves could not be collected: {e}"))?;
        return Ok(if collected == Collected::Busy { Waiting::StillOpen } else { Waiting::Collected });
    }
    match emulator_saves(app, &game)? {
        Located::At(folder) => {
            let since = UNIX_EPOCH + Duration::from_secs((since - 2).max(0) as u64);
            for place in folder.oldest_first() {
                super::collect_saves(app, &place.bridge, &game, &|t| record.wrote(t)).await.map_err(|e| format!("Saves could not be collected: {e}"))?;
            }
            crate::save_files::made(&game.save_dir, since)?;
        }
        Located::NotYet(why) => return Ok(Waiting::Locked(why)),
        // The save the game may make there later isn't progress on the one Romora holds.
        Located::NoFolderYet(_) if saves::has_save(&game.save_dir) => return Ok(Waiting::NoFolder),
        Located::NoFolderYet(_) | Located::Foreign(_) | Located::Nowhere => {}
    }
    Ok(Waiting::Collected)
}

/// Before another game starts in the app the saves of `game_id`'s neighbours are still in: brings
/// those back, so what is written from now on is only the new game's. An error means that
/// didn't work, and starting could mix the saves of the two games up.
pub(super) async fn make_way(app: &AppHandle, m: &Manifest, game_id: &str) -> Result<(), String> {
    for (id, game) in waiting_in(app, &m.id).await?.into_iter().filter(|(id, _)| id != game_id) {
        let collected = match game.map(|g| (g.title.clone(), g)) {
            Ok((title, game)) => match collect_waiting(app, &id).await {
                Ok(waiting) => waiting,
                // A game's own export never holds another's saves: it can wait.
                Err(e) if handoff_saves(app, &game).await.is_some() => {
                    log::warn!("game {id}: its saves stay waiting: {e}");
                    Waiting::StillOpen
                }
                Err(e) => return Err(format!("{title} was played in {} before, and its saves have to come back first. {e}", m.name)),
            },
            // Not in the library (now): there is nowhere to bring them back to yet.
            Err(_) => Waiting::StillOpen,
        };
        app.state::<Launcher>().records.update(&id, |r| r.stop_waiting_from(crate::romm::now()))?;
        if collected != Waiting::StillOpen {
            // On its own: a question or a failure about the other game's saves doesn't stop this one.
            sync_collected(app, id, collected == Waiting::Collected);
        }
    }
    Ok(())
}

/// Before the app of catalog entry `id` is uninstalled, with everything in it: brings back the
/// saves its games left waiting. An error means some would be lost. `locked_too`: also when
/// Romora can't see them. Returns the games whose saves came back, for [`after_uninstall`].
pub(crate) async fn collect_before_uninstall(app: &AppHandle, id: &str, locked_too: bool) -> Result<Vec<String>, String> {
    let mut back = Vec::new();
    for (game, file) in waiting_in(app, id).await? {
        let title = match file {
            Ok(file) => file.title,
            Err(e) if gone(&e) => continue,
            Err(e) => return Err(format!("A game's last saves are still in it, and uninstalling would delete them. Romora can't look that game up now: {e}")),
        };
        let lost = |why: &str| format!("{title}'s last saves are still in it, and uninstalling would delete them. {why}");
        match collect_waiting(app, &game).await.map_err(|e| lost(&e))? {
            Waiting::StillOpen => return Err(lost("Close the game, then try again.")),
            Waiting::Locked(why) if locked_too => return Err(lost(&why)),
            Waiting::Collected | Waiting::Locked(_) | Waiting::NoFolder => back.push(game),
        }
    }
    Ok(back)
}

/// The app is gone: what `games` saved in it is in their save folders, and only has to sync.
pub(crate) fn after_uninstall(app: &AppHandle, games: Vec<String>) {
    for id in games {
        sync_collected(app, id, true);
    }
}

/// Syncs a game whose waiting saves are in its save folder already. `done`: that was all of them.
fn sync_collected(app: &AppHandle, id: String, done: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let synced = match saves::sync_game(&app, &id).await {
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
/// file (an error: see [`gone`]). Two entries can be the same Android app.
async fn waiting_in(app: &AppHandle, id: &str) -> Result<Vec<(String, Result<GameFile, String>)>, String> {
    let waiting = app.state::<Launcher>().records.waiting();
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let handle = app.clone();
    let apps = tauri::async_runtime::spawn_blocking(move || crate::apps::installed_apps(handle)).await.map_err(|e| e.to_string())??;
    let mut out = Vec::new();
    for (game, _) in waiting.into_iter().filter(|(_, choice)| same_app(&apps, choice, id)) {
        let file = app.state::<Library>().game_file(&game).await;
        out.push((game, file));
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
            let undecided = !report.conflicts.is_empty() || !report.gone_from_romm.is_empty();
            session::after_play(app, game_id, Ok(report));
            emit(app, game_id, if undecided { Stage::SavesNotSynced } else { Stage::SavesSynced }, None, None, None);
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
    let mut dirs: Vec<PathBuf> = match emulator_saves(&app, &game) {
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
        if let Err(e) = emulator_saves(&app, &game) {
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

/// On app start: syncs every game whose saves were left waiting last time.
pub fn on_start(app: &AppHandle) {
    let pending = app.state::<Launcher>().records.pending_syncs();
    if pending.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for id in pending {
            report(&app, &id, settle(&app, &id).await);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
