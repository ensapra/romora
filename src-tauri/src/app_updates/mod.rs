//! Newer releases of installed ports and emulators. One answer to "is there an update for X",
//! used by the list the UI shows, the background run that installs them, and Play, which looks
//! before each launch.
//!
//! A release the player turned down (Android's install screen closed without installing, a
//! cancelled download, an older version picked on purpose) stays listed, and Romora doesn't
//! install it by itself again. What was found last is kept in memory and sent to the UI as
//! `app-updates-changed`; release lists are kept for a while so looking often costs no requests.

mod versions;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::addons::releases::{self, Channel, Release};
use crate::apps::{self, Installed};
use crate::catalog::{self, Manifest};
use crate::downloads::{self, Downloads, Status, Step};
use crate::launcher::Launcher;
use crate::library::Library;
use crate::locks::MutexExt;

/// How old a release list may be when the player is about to play.
const FRESH: Duration = Duration::from_secs(5 * 60);
/// How old it may be for the list and the background run. A forge allows few requests an hour.
pub const RECENT: Duration = Duration::from_secs(60 * 60);
/// A list that couldn't be read is asked for again after this.
const RETRY: Duration = Duration::from_secs(60);
/// Play waits this long for the newest release, then starts what is installed.
const LOOK: Duration = Duration::from_secs(4);
/// How often Romora installs updates by itself, in seconds, and how often it sees whether that is due.
const EVERY: i64 = 6 * 3600;
const TICK: Duration = Duration::from_secs(10 * 60);

/// A newer release in the channel an install follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppUpdate {
    pub id: String,
    pub current: String,
    pub latest: String,
    pub channel: Channel,
    /// The player turned this one down: Romora doesn't install it by itself.
    pub declined: bool,
}

/// What was found last, by catalog id.
static KNOWN: Mutex<BTreeMap<String, AppUpdate>> = Mutex::new(BTreeMap::new());

// ---------- Which release is newer ----------

/// Whether an install on `channel` may update to a release on `other`. With prereleases on in
/// Settings, stable and prerelease installs take whichever is newest; nightlies stay nightlies.
fn follows(channel: Channel, other: Channel, prereleases: bool) -> bool {
    channel == other || (prereleases && channel != Channel::Nightly && other != Channel::Nightly)
}

/// The release that is installed, as its list may name it. Android's own version name comes
/// first, unless Romora saw it appear when it installed a release: that release it is, however
/// the app names itself.
fn installed_release<'a>(i: &'a Installed, list: &[Release]) -> &'a str {
    if let Some(seen) = i.on_device.as_ref().filter(|s| s.reported == i.version) {
        return &seen.release;
    }
    // A version name that says nothing: what Romora last downloaded for it is the best guess.
    let readable = list.iter().any(|r| versions::newer(r, &i.version, list).is_some());
    if !readable && !i.downloaded.is_empty() { &i.downloaded } else { &i.version }
}

/// The installed release under the name its list gives it.
pub fn release_name(i: &Installed, list: &[Release]) -> String {
    let have = installed_release(i, list);
    versions::find(list, have).map_or(have, |r| &r.version).to_string()
}

/// The newest release `i` may update to, None when it has it. `usable`: there is a file for this
/// device in it.
fn newer<'a>(i: &Installed, list: &'a [Release], prereleases: bool, usable: impl Fn(&Release) -> bool) -> Option<&'a Release> {
    let have = installed_release(i, list);
    // Romora installed a release its project has since taken down: any other replaces it. For an
    // Android app that got there another way, nothing says which is newer.
    let unknown = i.on_device.is_none() && i.package.is_empty();
    list.iter()
        .filter(|r| follows(i.channel, r.channel, prereleases))
        .find(|r| versions::newer(r, have, list).unwrap_or(unknown) && usable(r))
}

// ---------- Looking ----------

type Looked = (Instant, Result<Arc<Vec<Release>>, String>);
static LISTS: Mutex<Option<HashMap<String, Looked>>> = Mutex::new(None);

/// Every release of `m` for this device, newest first, asked for at most every `max_age`.
pub async fn releases_of(m: &Manifest, max_age: Duration) -> Result<Arc<Vec<Release>>, String> {
    let m = releases::for_platform(m, catalog::current_platform());
    let key = format!("{} {} {}", m.id, m.addon, m.source.repo);
    if let Some((at, looked)) = LISTS.locked().get_or_insert_default().get(&key) {
        if at.elapsed() < if looked.is_ok() { max_age } else { RETRY } {
            return looked.clone();
        }
    }
    let looked = releases::list(&m).await.map(Arc::new);
    LISTS.locked().get_or_insert_default().insert(key, (Instant::now(), looked.clone()));
    looked
}

/// The update for one install, if there is one. The single place that decides it.
async fn update_for(app: &AppHandle, m: &Manifest, i: &Installed, max_age: Duration) -> Result<Option<AppUpdate>, String> {
    let platform = catalog::current_platform();
    // The player's own copy is theirs to update, and a store updates what it installed.
    if i.linked || m.store_page(platform).is_some() {
        return Ok(None);
    }
    let list = releases_of(m, max_age).await?;
    let elsewhere = m.build_for(platform).is_some_and(|b| b.url.is_some());
    let prereleases = app.state::<Library>().settings().prereleases;
    let found = newer(i, &list, prereleases, |r| elsewhere || releases::pick(m, r, platform).is_ok());
    Ok(found.map(|r| AppUpdate {
        id: i.id.clone(),
        current: i.version.clone(),
        latest: r.version.clone(),
        channel: r.channel,
        declined: Declined::load(app).has(&i.id, &r.version),
    }))
}

/// Looks for updates of everything installed, and tells the UI. An entry whose releases can't be
/// read now keeps what was found before.
async fn look(app: &AppHandle) -> Result<Vec<AppUpdate>, String> {
    let handle = app.clone();
    let installed = tauri::async_runtime::spawn_blocking(move || apps::installed_apps(handle)).await.map_err(|e| e.to_string())??;
    let looks = installed.iter().filter_map(|i| Some((i, catalog::find(&i.id)?))).map(|(i, m)| async move {
        update_for(app, &m, i, RECENT).await.unwrap_or_else(|e| {
            log::warn!("No update check for {}: {e}", i.id);
            KNOWN.locked().get(&i.id).filter(|u| u.current == i.version).cloned()
        })
    });
    let found: Vec<AppUpdate> = futures_util::future::join_all(looks).await.into_iter().flatten().collect();
    know(app, |known| *known = found.iter().map(|u| (u.id.clone(), u.clone())).collect());
    Ok(found)
}

/// Changes what is known and tells the UI when that made a difference.
fn know(app: &AppHandle, change: impl FnOnce(&mut BTreeMap<String, AppUpdate>)) {
    let mut known = KNOWN.locked();
    let before = known.clone();
    change(&mut known);
    if *known != before {
        let _ = app.emit("app-updates-changed", known.values().collect::<Vec<_>>());
    }
}

/// Installed ports and emulators with a newer release in their channel. Nothing but the
/// player's prerelease setting ever moves an install to another channel.
#[tauri::command]
pub async fn app_updates(app: AppHandle) -> Result<Vec<AppUpdate>, String> {
    look(&app).await
}

// ---------- Turned down ----------

/// The release of each app the player turned down, kept in `<app data>/app-updates.json`.
#[derive(Default)]
struct Declined(BTreeMap<String, String>);

impl Declined {
    fn path(app: &AppHandle) -> Option<PathBuf> {
        Some(app.path().app_data_dir().ok()?.join("app-updates.json"))
    }

    fn load(app: &AppHandle) -> Self {
        let read = Self::path(app).and_then(|p| std::fs::read(p).ok());
        Self(read.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
    }

    fn has(&self, id: &str, version: &str) -> bool {
        self.0.get(id).is_some_and(|v| v == version)
    }
}

/// Notes that the player doesn't want `version` of `id`, or (None) that they changed their mind.
fn decline(app: &AppHandle, id: &str, version: Option<&str>) {
    static WRITING: Mutex<()> = Mutex::new(());
    let _guard = WRITING.locked();
    let mut declined = Declined::load(app);
    let before = match version {
        Some(v) => declined.0.insert(id.into(), v.into()),
        None => declined.0.remove(id),
    };
    if before.as_deref() != version {
        let saved = Declined::path(app).ok_or("no data folder".to_string()).and_then(|p| std::fs::write(p, serde_json::to_vec_pretty(&declined.0).unwrap_or_default()).map_err(|e| e.to_string()));
        if let Err(e) = saved {
            log::warn!("Could not note the update of {id} turned down: {e}");
        }
    }
    know(app, |known| {
        if let Some(u) = known.get_mut(id) {
            u.declined = version == Some(u.latest.as_str());
        }
    });
}

/// The player picked `version` of `id` themselves. With a newer one out they chose to stay
/// behind it, so Play and the background run leave it alone until a newer release than that.
pub fn picked(app: &AppHandle, id: &str, version: &str) {
    let (app, id, version) = (app.clone(), id.to_string(), version.to_string());
    tauri::async_runtime::spawn(async move {
        let Some(m) = catalog::find(&id) else { return };
        let list = releases_of(&m, RECENT).await.unwrap_or_default();
        let channel = versions::find(&list, &version).map(|r| r.channel).unwrap_or_default();
        let install = Installed { channel, ..Installed::new(&id, &version) };
        let prereleases = app.state::<Library>().settings().prereleases;
        decline(&app, &id, newer(&install, &list, prereleases, |_| true).map(|r| r.version.as_str()));
    });
}

// ---------- Installing them ----------

/// Updates that failed since Romora started, by id: tried again on request or next time, not at
/// every Play.
static FAILED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// Whether Romora may install this update by itself now.
fn wanted(app: &AppHandle, u: &AppUpdate) -> bool {
    app.state::<Library>().settings().auto_update_apps && !u.declined && FAILED.locked().get(&u.id) != Some(&u.latest)
}

/// Installs an update through Downloads and waits for it. `playing`: Play waits for it too.
async fn install(app: &AppHandle, u: &AppUpdate, playing: bool) -> Result<(), String> {
    // Refused before it starts (Android: a copy Romora can't replace): said once, not at every Play.
    let job = downloads::queue_app_version(app, &u.id, Some(u.latest.clone())).inspect_err(|_| drop(FAILED.locked().insert(u.id.clone(), u.latest.clone())))?;
    if playing {
        app.state::<Downloads>().hurry(&job);
    }
    let result = until_installed(app, &job).await;
    if let Err(e) = &result {
        log::warn!("{} was not updated to {}: {e}", u.id, u.latest);
        // Android's install step fails when the player closes its screen, or when Android
        // refuses the app over the one installed. Neither changes by asking again.
        let refused = cfg!(target_os = "android") && app.state::<Downloads>().find(&job).is_some_and(|j| j.step == Step::Install);
        if refused || app.state::<Downloads>().find(&job).is_none() {
            decline(app, &u.id, Some(&u.latest));
        } else {
            FAILED.locked().insert(u.id.clone(), u.latest.clone());
        }
    }
    result
}

/// Waits for a download, but not for one the player pauses.
async fn until_installed(app: &AppHandle, job: &str) -> Result<(), String> {
    let done = downloads::wait(app, job);
    tokio::pin!(done);
    loop {
        tokio::select! {
            result = &mut done => return result,
            _ = tokio::time::sleep(Duration::from_millis(500)) => {
                if app.state::<Downloads>().find(job).is_some_and(|j| j.status == Status::Paused) {
                    return Err("its download is paused".into());
                }
            }
        }
    }
}

/// Before `m` starts with game `game_id`: looks for a newer release and installs it when
/// updating by itself is on. Whatever goes wrong, the game starts with what is installed.
/// Returns something for the player to know.
pub async fn before_launch(app: &AppHandle, m: &Manifest, game_id: &str) -> Option<String> {
    let handle = app.clone();
    let id = m.id.clone();
    let i = tauri::async_runtime::spawn_blocking(move || crate::launcher::install::installed(&handle, &id)).await.ok()??;
    if i.linked {
        return None;
    }
    // One already on its way is waited for: its files must not change under the game.
    let job = format!("app:{}", m.id);
    match app.state::<Downloads>().find(&job).map(|j| j.status) {
        Some(Status::Queued | Status::Running) => {
            app.state::<Downloads>().hurry(&job);
            let e = until_installed(app, &job).await.err()?;
            return Some(format!("{} was not updated: {e}", m.name));
        }
        Some(Status::Paused) => return None,
        _ => {}
    }
    // Looked for in a task of its own, so an answer that comes too late still counts next time.
    let (handle, entry) = (app.clone(), m.clone());
    let looking = tauri::async_runtime::spawn(async move {
        let found = update_for(&handle, &entry, &i, FRESH).await?;
        know(&handle, |known| match &found {
            Some(u) => drop(known.insert(u.id.clone(), u.clone())),
            None => drop(known.remove(&entry.id)),
        });
        Ok::<_, String>(found)
    });
    let automatic = app.state::<Library>().settings().auto_update_apps;
    let update = match tokio::time::timeout(LOOK, looking).await {
        Ok(Ok(Ok(found))) => found?,
        Ok(Ok(Err(e))) => return automatic.then(|| format!("Couldn't look for a newer {}: {e}", m.name)),
        Ok(Err(_)) | Err(_) => return automatic.then(|| format!("Couldn't look for a newer {} in time.", m.name)),
    };
    if !wanted(app, &update) {
        return None;
    }
    // Saves the last session left in it come out first. When they can't (it is still open),
    // the update waits for another time.
    if matches!(crate::launcher::collect_waiting_saves(app, game_id).await, Err(_) | Ok(crate::launcher::Waiting::StillOpen)) {
        return None;
    }
    let e = install(app, &update, true).await.err()?;
    Some(format!("{} was not updated to {}: {e}", m.name, update.latest))
}

/// Unix seconds of the last run; 0 = not yet since launch.
static LAST: AtomicI64 = AtomicI64::new(0);

/// Ports and emulators updating themselves (Settings › Downloads): on launch and every 6 hours,
/// each install with a newer release is queued in Downloads. Never while a game is open, so its
/// files don't change under it; the next look after it closes picks them up.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Let the Addons read their catalogs first.
        tokio::time::sleep(Duration::from_secs(90)).await;
        loop {
            if crate::romm::now() - LAST.load(Ordering::Relaxed) >= EVERY {
                run(&app).await;
            }
            tokio::time::sleep(TICK).await;
        }
    });
}

/// Runs now (the switch was just turned on).
pub fn run_now(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { run(&app).await });
}

async fn run(app: &AppHandle) {
    let playing = || app.state::<Launcher>().is_playing();
    if playing() {
        return;
    }
    LAST.store(crate::romm::now(), Ordering::Relaxed);
    let updates = match look(app).await {
        Ok(updates) => updates,
        Err(e) => return log::warn!("Could not look for port and emulator updates: {e}"),
    };
    // Android asks the player to confirm each install, so there they stay a tap away.
    if cfg!(target_os = "android") {
        return;
    }
    for u in updates {
        let paused = app.state::<Downloads>().find(&format!("app:{}", u.id)).is_some_and(|j| j.status == Status::Paused);
        if paused || !wanted(app, &u) {
            continue;
        }
        if playing() {
            // The rest at the next look after the game.
            LAST.store(0, Ordering::Relaxed);
            return;
        }
        // Each notes its own failure; the next one goes on.
        let _ = install(app, &u, false).await;
    }
}

#[cfg(test)]
mod tests;
