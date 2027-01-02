//! Android: finds saves made while Romora wasn't the one that started the game (RetroArch opened
//! on its own, say), each time Romora opens or comes back to the front, and in the background
//! check when that is on (`background`).
//!
//! Finding them reads file times only (`bridge::own_saves`). A game with a newer save is then
//! marked as waiting, like after playing it, and the quiet sync does the rest: backups, upload,
//! and asking the player when both sides changed.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::AppHandle;

use super::save_folder::{self, Located};
use super::{bridge, manifest, quiet_sync};
use crate::background::Core;

/// Coming back to Romora sooner than this after the last look doesn't look again.
const AGAIN: Duration = Duration::from_secs(60);
/// How often saves still being written are looked at again before leaving them for next time.
const LOOKS: usize = 3;
/// How long saves must stay unchanged once their game closed, or the device was locked in it:
/// the emulator only has its last writes to finish.
#[cfg(target_os = "android")]
const CLOSED: Duration = Duration::from_secs(10);

/// When Romora last looked. Held while it looks, so there is only one look at a time.
static LAST: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);

/// A game's own saves in the program it is played with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Saves {
    game: String,
    /// The program they are in, and their names in its folder.
    program: String,
    files: Vec<String>,
    /// When the game last saved without Romora, if it did.
    saved: Option<SystemTime>,
}

/// Looks for new saves and syncs them, while Romora's window is open.
pub(super) fn check(app: &AppHandle) {
    let core = Core::of(app);
    if !cfg!(target_os = "android") || !core.library.saves_on_romm() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let Ok(mut last) = LAST.try_lock() else { return };
        if last.is_some_and(|at| at.elapsed() < AGAIN) {
            return;
        }
        look_until_written(&core, quiet_sync::STABLE).await;
        *last = Some(Instant::now());
    });
}

/// The background check: looks now. `closed`: a game just left the screen, or the device was
/// locked, maybe in a game Romora started. Returns the games whose saves need the player, by name.
#[cfg(target_os = "android")]
pub(crate) async fn check_now(core: &Core, closed: bool) -> Vec<String> {
    if !core.library.saves_on_romm() {
        return Vec::new();
    }
    let mut stable = quiet_sync::STABLE;
    if closed {
        stable = CLOSED;
        tokio::time::sleep(CLOSED).await;
        let playing = core.launcher.running().as_ref().filter(|r| r.session_started && !r.finishing).map(|r| r.game_id.clone());
        if let Some(game) = playing {
            quiet_sync::sync_while_open(core, &game).await;
            return Vec::new();
        }
    }
    let mut last = LAST.lock().await;
    let asks = look_until_written(core, stable).await;
    *last = Some(Instant::now());
    log::info!("Background save check done; {} games need the player", asks.len());
    asks
}

/// Looks again after a while when some saves were still being written.
async fn look_until_written(core: &Core, stable: Duration) -> Vec<String> {
    let mut asks = BTreeSet::new();
    for _ in 0..LOOKS {
        if !look(core, &mut asks, stable).await {
            break;
        }
        tokio::time::sleep(stable).await;
    }
    asks.into_iter().collect()
}

/// One look at every game played through Romora. Returns whether some saves were still being
/// written; `asks` gets the names of the games that need the player.
async fn look(core: &Core, asks: &mut BTreeSet<String>, stable: Duration) -> bool {
    let launcher = &core.launcher;
    // Found before, but they couldn't sync then (RomM out of reach).
    for game in launcher.records.pending_syncs() {
        if launcher.records.get(&game).only_ended_sessions() && !launcher.is_playing() {
            settle(core, &game, asks).await;
        }
    }
    let mut all = Vec::new();
    for (game, _) in launcher.records.choices() {
        // The game being played has its own sync afterwards.
        if launcher.is_playing() {
            return false;
        }
        match own_saves(core, &game).await {
            Ok(own) => all.extend(own),
            Err(e) => log::info!("game {game}: could not look for new saves: {e}"),
        }
    }
    let (ready, writing) = ready(&all, SystemTime::now(), stable);
    for (game, saved) in ready {
        if launcher.is_playing() {
            return false;
        }
        let at = saved.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        super::note_played(core, &game, at);
        // Waiting after a session already: that sync takes these too.
        if launcher.records.get(&game).pending_sync.is_some() {
            continue;
        }
        match launcher.records.update(&game, |r| r.wait_for_ended_session(at)) {
            Ok(()) => {
                log::info!("game {game}: saved outside Romora; syncing");
                settle(core, &game, asks).await;
            }
            Err(e) => log::warn!("game {game}: could not note its new saves: {e}"),
        }
    }
    writing
}

async fn settle(core: &Core, game: &str, asks: &mut BTreeSet<String>) {
    if quiet_sync::settle_later(core, game).await {
        asks.insert(core.library.game_file(game).await.map_or_else(|_| "A game".into(), |g| g.title));
    }
}

async fn own_saves(core: &Core, id: &str) -> Result<Option<Saves>, String> {
    let Some(program) = core.launcher.records.get(id).waiting_in() else { return Ok(None) };
    let game = core.library.game_file(id).await?;
    if !bridge::has_noted(&game.save_dir) {
        return Ok(None);
    }
    let Located::At(folder) = save_folder::locate(&core.library, &manifest(&program)?, &game, None)? else { return Ok(None) };
    let mut saves = Saves { game: id.to_string(), program, files: Vec::new(), saved: None };
    for place in &folder.places {
        let own = bridge::own_saves(&place.bridge, &game.save_dir, &game.path)?;
        saves.files.extend(own.files);
        saves.saved = saves.saved.max(own.saved);
    }
    Ok(Some(saves))
}

/// The games with new saves to sync now, each with when it saved, and whether others are still
/// being written. A save that is more than one game's (a memory card, a port both play in) is
/// left alone, also when only one of them seems to have something new: Romora never guesses.
fn ready(all: &[Saves], now: SystemTime, stable: Duration) -> (Vec<(String, SystemTime)>, bool) {
    let mut owners: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
    for s in all {
        for file in &s.files {
            owners.entry((&s.program, file)).or_default().insert(&s.game);
        }
    }
    let (mut ready, mut writing) = (Vec::new(), false);
    for s in all {
        let Some(saved) = s.saved else { continue };
        if s.files.iter().any(|file| owners[&(s.program.as_str(), file.as_str())].len() > 1) {
            log::info!("game {}: new saves in {} could be another game's; left alone", s.game, s.program);
        } else if now.duration_since(saved).is_ok_and(|age| age < stable) {
            writing = true;
        } else {
            // Also a time in the future: the clock was set back.
            ready.push((s.game.clone(), saved));
        }
    }
    (ready, writing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saves(game: &str, program: &str, file: &str, saved: Option<u64>) -> Saves {
        Saves { game: game.into(), program: program.into(), files: vec![file.into()], saved: saved.map(|at| UNIX_EPOCH + Duration::from_secs(at)) }
    }

    #[test]
    fn only_finished_saves_of_one_game_sync() {
        let now = UNIX_EPOCH + Duration::from_secs(1000);
        let games = |all: &[Saves]| {
            let (ready, writing) = ready(all, now, Duration::from_secs(45));
            (ready.into_iter().map(|(game, _)| game).collect::<Vec<_>>().join(" "), writing)
        };
        let (a, b) = (saves("a", "retroarch", "A.srm", Some(900)), saves("b", "retroarch", "B.srm", Some(900)));
        assert_eq!(games(&[a.clone(), b.clone()]), ("a b".to_string(), false));
        assert_eq!(games(&[saves("a", "retroarch", "A.srm", Some(990)), b]), ("b".to_string(), true), "still being written");
        assert_eq!(games(&[a, saves("c", "retroarch", "C.srm", None)]), ("a".to_string(), false), "nothing new");
        assert_eq!(games(&[saves("a", "one", "A.srm", Some(900)), saves("b", "two", "A.srm", Some(900))]).0, "a b", "different programs");
        assert_eq!(games(&[saves("a", "one", "A.srm", Some(5000))]).0, "a", "the clock was set back");
        // Played b after a, both through Romora: only a's note is older than b's save.
        assert_eq!(games(&[saves("a", "port", "save/1", Some(900)), saves("b", "port", "save/1", None)]), (String::new(), false), "b's, not a's");
    }
}
