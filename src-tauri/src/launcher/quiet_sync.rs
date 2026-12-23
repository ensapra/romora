//! Android: after an external game, its saves are synced quietly.
//!
//! A game is marked "saves pending" (in `play.json`) as soon as Android accepts its launch,
//! and stays marked until its saves synced, so a Romora that Android closed during play, or a
//! sync that failed, is caught up on the next app start (`on_start`, straight away) and before
//! the next Play of that game. When Romora sees the game close (`game_watch`: Usage access, an
//! app in its app container, a Handoff close notice), it syncs right away. Otherwise, back in
//! Romora, it waits until the game's save files stop changing, then collects and syncs them.
//! Uploads keep a backup of the RomM copy they replace.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

use super::bridge::{self, Bridge};
use super::status::{emit, Stage};
use super::{manifest, session, Launcher};
use crate::catalog;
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

/// Where the game's emulator keeps its saves on this device, as at launch.
/// Saves in the app's own shared folder are pulled into Romora's copy first.
fn emulator_saves(app: &AppHandle, game: &GameFile) -> Result<Option<Bridge>, String> {
    let Some(choice) = app.state::<Launcher>().records.get(&game.id).choice else { return Ok(None); };
    let m = manifest(&choice)?;
    let platform = catalog::current_platform();
    if let Some(package) = super::app_folders::package(app, &m, platform) {
        match super::app_folders::patched(app, &m.saves, platform, &game.platform, &package, &game.id) {
            Ok(Some((loc, folder))) => {
                let at = bridge::Where { install: Path::new(""), program_dir: Path::new(""), rom: &game.path, system: &game.platform,
                    shared: None, provider: Some(&folder.copy), app_files: None };
                return Ok(bridge::folder(std::slice::from_ref(&loc), platform, &at));
            }
            Err(e) => return Err(format!("Patched saves unavailable: {e}")),
            Ok(None) => {}
        }
    }
    Ok(emulator_saves_unpatched(app, game))
}

fn emulator_saves_unpatched(app: &AppHandle, game: &GameFile) -> Option<Bridge> {
    let choice = app.state::<Launcher>().records.get(&game.id).choice?;
    let m = manifest(&choice).ok()?;
    let platform = catalog::current_platform();
    let shared = match super::app_folders::package(app, &m, platform) {
        Some(package) => crate::platform::applications::shared_root_for(app, &package),
        None => crate::platform::applications::shared_root(app),
    };
    let app_files = super::app_folders::package(app, &m, platform).and_then(|p| crate::platform::container::app_folders(app, &p));
    let at = bridge::Where { install: Path::new(""), program_dir: Path::new(""), rom: &game.path, system: &game.platform, shared: shared.as_deref(), provider: None, app_files: app_files.as_ref() };
    match bridge::reachable(&m.saves, platform, &at).filter(|l| l.provider.is_some()) {
        Some(loc) => {
            let package = super::app_folders::package(app, &m, platform)?;
            let folder = super::app_folders::open(app, loc, &package, false)
                .map_err(|e| log::warn!("game {}: app folder unavailable: {e}", game.id))
                .ok()??;
            bridge::folder(std::slice::from_ref(loc), platform, &bridge::Where { provider: Some(&folder.copy), ..at })
        }
        None => bridge::folder(&m.saves, platform, &at),
    }
}

/// Marks a game's saves as waiting for a sync. `since`: unix seconds the session started.
/// Saves already waiting keep their earlier start, so their files are still collected.
/// Returns what was noted before, for [`restore_pending`].
pub(super) fn mark_pending(app: &AppHandle, game_id: &str, since: i64) -> Option<i64> {
    let before = app.state::<Launcher>().records.get(game_id).pending_sync;
    let since = before.map_or(since, |b| b.min(since));
    if let Err(e) = app.state::<Launcher>().records.update(game_id, |r| r.pending_sync = Some(since)) {
        log::warn!("game {game_id}: could not note pending saves: {e}");
    }
    before
}

/// Puts back what [`mark_pending`] replaced, when the game didn't start after all.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(super) fn restore_pending(app: &AppHandle, game_id: &str, before: Option<i64>) {
    if let Err(e) = app.state::<Launcher>().records.update(game_id, |r| r.pending_sync = before) {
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
}

/// Collects the emulator's saves and syncs them with RomM, if the game has saves waiting.
/// Clears the mark only when everything went through; an error means the saves are still
/// waiting.
pub(super) async fn settle(app: &AppHandle, game_id: &str) -> Result<Settled, String> {
    let launcher = app.state::<Launcher>();
    if launcher.records.get(game_id).pending_sync.is_none() {
        return Ok(Settled::Synced(saves::Report::default()));
    }
    if !collect_waiting(app, game_id).await? {
        return Ok(Settled::StillOpen);
    }
    let report = saves::sync_game(app, game_id).await?;
    if let Some(e) = report.errors.first() {
        return Err(e.clone());
    }
    launcher.records.update(game_id, |r| r.pending_sync = None)?;
    Ok(Settled::Synced(report))
}

/// Brings waiting saves from the emulator to the game's save folder, without syncing them:
/// they stay marked as waiting. False when the game says it is still open.
pub(crate) async fn collect_waiting(app: &AppHandle, game_id: &str) -> Result<bool, String> {
    // Never in the middle of a sync, or of a change of playthrough.
    let _guard = saves::SYNC_LOCK.lock().await;
    let Some(since) = app.state::<Launcher>().records.get(game_id).pending_sync else { return Ok(true) };
    let game = app.state::<Library>().game_file(game_id).await?;
    // A game with Handoff saves exports them itself; else the emulator's folder is read.
    if let Some((found, saves)) = handoff_saves(app, &game).await {
        let collected = found.collect(&saves).await.map_err(|e| format!("Saves could not be collected: {e}"))?;
        if collected == Collected::Busy {
            return Ok(false);
        }
    } else if let Some(b) = emulator_saves(app, &game)? {
        let since = UNIX_EPOCH + Duration::from_secs((since - 2).max(0) as u64);
        super::collect_saves(&b, &game, since)
            .map_err(|e| format!("Saves could not be collected: {e}"))?;
        crate::save_files::made(&game.save_dir, since)?;
    }
    Ok(true)
}

/// The game's Handoff saves, for the way to play it was last played with.
async fn handoff_saves(app: &AppHandle, game: &GameFile) -> Option<(super::handoff::Found, GameSaves)> {
    let choice = app.state::<Launcher>().records.get(&game.id).choice?;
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
    let bridge = match emulator_saves(&app, &game) {
        Ok(bridge) => bridge,
        Err(e) => return report(&app, &game_id, Err(e)),
    };
    // Experimental: an app in Romora's app container says when it closed.
    let contained = app.state::<Launcher>().records.get(&game_id).choice.and_then(|c| manifest(&c).ok()).and_then(|m| super::app_folders::package(&app, &m, catalog::current_platform()));
    let dirs: Vec<PathBuf> = bridge.iter().map(|b| b.dir.clone()).chain([game.save_dir.clone()]).collect();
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
        let running = match &contained {
            Some(package) => {
                let (app, package) = (app.clone(), package.clone());
                tauri::async_runtime::spawn_blocking(move || crate::platform::container::running(&app, &package)).await.ok().flatten()
            }
            None => None,
        };
        // Still running in the container: Romora is in front, so the app sits in the
        // background (Android apps stay alive there until the system or the player closes
        // them). Its saves sync once its save folder has been quiet for a while, as for apps
        // outside the container, rather than waiting for a close that may never come.
        let closed = std::mem::take(&mut closed_now)
            || running == Some(false)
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
