//! Playthroughs: a game's saves in one of its RomM channels (RomM 5.5+).
//!
//! Each game syncs with one channel: the one picked in its info, else "default", the one other
//! RomM apps use. Each upload becomes a new snapshot, so RomM keeps every version. Which
//! channel each game uses is remembered in `<saves>/.romora/playthroughs.json`, beside the sync
//! state, so it moves with the folder. A channel holds one save: for a game whose saves travel
//! in an archive that is the archive, and raw files brought in beside it stay plain saves.
//! Servers without channels, games without a ROM file, and games with several save files and no
//! archive keep syncing plain saves on the implicit default.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

mod switch;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::config::RommAuth;
use crate::library::Library;
use crate::locks::MutexExt;
use crate::romm::{self, RemoteSave, Rom};
use crate::romm_channels::{self as channels, Channel, Pushed, Target, DEFAULT_LABEL};
use crate::saves::{self, Remote, Romm};
use crate::storage::Place;
use switch::To;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Entry {
    /// The ROM file the game's channels belong to (None: the game has no file).
    #[serde(default)]
    file_id: Option<i64>,
    /// The channel picked in the game's info; None: "default".
    #[serde(default)]
    channel: Option<String>,
}

type Entries = BTreeMap<i64, Entry>;

fn path(root: &Path) -> PathBuf {
    root.join(saves::META_DIR).join("playthroughs.json")
}

fn load(root: &Path) -> Entries {
    std::fs::read_to_string(path(root)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn store(root: &Path, entries: &Entries) -> Result<(), String> {
    let p = path(root);
    std::fs::create_dir_all(p.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// The ROM file id of a game, looked up once.
async fn file_id(auth: &RommAuth, root: &Path, rom: &Rom) -> Result<Option<i64>, String> {
    let mut entries = load(root);
    if let Some(id) = entries.get(&rom.id).and_then(|e| e.file_id) {
        return Ok(Some(id));
    }
    let id = channels::rom_file_id(auth, rom).await?;
    if id.is_some() {
        entries.entry(rom.id).or_default().file_id = id;
        store(root, &entries)?;
    }
    Ok(id)
}

/// The channel a game uses among its channels: the one picked, else "default".
fn chosen<'a>(list: &'a [Channel], picked: Option<&str>) -> Option<&'a Channel> {
    match picked {
        Some(id) => list.iter().find(|c| c.id == id),
        None => list.iter().find(|c| c.label == DEFAULT_LABEL),
    }
}

/// Saves through one channel. Its current snapshot is the game's save on RomM; while the
/// default channel is still empty, plain saves stand in, so saves from before channels count.
pub(crate) struct ChannelRemote {
    auth: RommAuth,
    file_id: i64,
    channel: Mutex<Option<Channel>>,
    plain_until_first_push: bool,
    /// The archive the channel is for; other files are plain saves. None: any file.
    archive: Option<String>,
    /// The channel nobody had to pick, where plain saves count too.
    implicit: bool,
}

/// The one archive a game's saves travel in: on this device, or the channel's current save.
/// None when there is none, or several (played as different ports).
fn archive_of<'a>(local: impl Iterator<Item = &'a String>, current: Option<&'a String>) -> Option<String> {
    let found: std::collections::BTreeSet<&String> = local.chain(current).filter(|n| n.ends_with(crate::save_files::ARCHIVE)).collect();
    (found.len() == 1).then(|| found.into_iter().next().cloned()).flatten()
}

/// What RomM holds for a game: the channel's save, and the plain saves that are not its
/// older copies. RomM keeps each version under the save's name with a time tag
/// (`Card A [2026-12-16_14-39-12-000].zip`); those are the channel's history, not saves of
/// their own. A tagged copy made after the channel's save (another device uploading without
/// channels) still counts, so it reaches the archive like any other arrival.
fn beside(current: Option<RemoteSave>, plain: Vec<RemoteSave>, archive: Option<&str>) -> Vec<RemoteSave> {
    let Some(current) = current else { return plain };
    // A version's save row can be written a moment after its snapshot.
    let made = romm::parse_time(&current.updated_at).map_or(i64::MAX, |t| t.saturating_add(60));
    let history = |s: &RemoteSave| {
        let name = channels::untagged(&s.file_name);
        name != s.file_name && (name == current.file_name || archive == Some(name.as_str())) && romm::parse_time(&s.updated_at).is_none_or(|t| t <= made)
    };
    let others = plain.into_iter().filter(|s| archive.is_some_and(|a| s.file_name != a) && s.file_name != current.file_name && !history(s));
    others.chain([current.clone()]).collect()
}

impl ChannelRemote {
    fn current(&self, rom_id: i64) -> Option<RemoteSave> {
        self.channel.locked().as_ref().and_then(|c| c.current.clone()).and_then(|s| s.as_remote_save(rom_id))
    }
}

impl Remote for ChannelRemote {
    async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String> {
        let current = self.current(rom_id);
        let plain = match current {
            None if self.plain_until_first_push => true,
            None => false,
            Some(_) => self.implicit && self.archive.is_some(),
        };
        let plain = if plain { romm::list_saves(&self.auth, Some(rom_id)).await? } else { Vec::new() };
        Ok(beside(current, plain, self.archive.as_deref()))
    }
    fn can_be_gone(&self, rom_id: i64, file: &str) -> bool {
        // A channel holds one save: under another name, this one was replaced, not deleted.
        self.archive.as_deref().is_none_or(|a| a == file) && self.current(rom_id).is_none_or(|s| s.file_name == file)
    }
    fn wants(&self, rom_id: i64, file: &str) -> bool {
        self.plain_until_first_push && self.current(rom_id).is_none() && self.archive.as_deref().is_none_or(|a| a == file)
    }
    async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String> {
        romm::download_save(&self.auth, save).await
    }
    async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String> {
        if self.archive.as_deref().is_some_and(|a| a != file) {
            return romm::upload_save(&self.auth, rom_id, None, file, bytes).await;
        }
        let (id, expected) = {
            let c = self.channel.locked();
            (c.as_ref().map(|c| c.id.clone()), c.as_ref().and_then(|c| c.current_snapshot_id))
        };
        let target = |id: &Option<String>| match id {
            Some(id) => Target::Channel(id.as_str()).owned(),
            None => Target::New(DEFAULT_LABEL).owned(),
        };
        let mut pushed = push(&self.auth, self.file_id, target(&id), expected, file, bytes.clone()).await?;
        // Another device moved the playthrough between this sync's look and its upload: RomM
        // kept this one as a branch. The sync already decided this copy goes up (unchanged
        // there since the last sync, or the player chose it), so it becomes the current; the
        // other stays in the history.
        if let Pushed::Moved { current } = pushed {
            pushed = push(&self.auth, self.file_id, target(&id), current.map(|s| s.id), file, bytes).await?;
        }
        let Pushed::Stored(snapshot) = pushed else { return Err("Another device keeps changing this playthrough. Try again.".into()) };
        let saved = snapshot.as_remote_save(rom_id).ok_or("RomM stored the playthrough without its save")?;
        let mut channel = self.channel.locked();
        // The server just made the channel: later files of this sync need to know it isn't empty.
        let c = channel.get_or_insert_with(|| Channel { id: String::new(), label: DEFAULT_LABEL.into(), current_snapshot_id: None, current: None, snapshot_count: 0, is_own: true });
        c.current_snapshot_id = Some(snapshot.id);
        c.current = Some(snapshot);
        Ok(saved)
    }
}

/// Where a push goes, owned so it can be built twice.
enum OwnedTarget {
    Channel(String),
    New(String),
}

trait IntoOwned {
    fn owned(self) -> OwnedTarget;
}

impl IntoOwned for Target<'_> {
    fn owned(self) -> OwnedTarget {
        match self {
            Target::Channel(id) => OwnedTarget::Channel(id.into()),
            Target::New(label) => OwnedTarget::New(label.into()),
        }
    }
}

async fn push(auth: &RommAuth, file_id: i64, target: OwnedTarget, expected: Option<i64>, file: &str, bytes: Vec<u8>) -> Result<Pushed, String> {
    let target = match &target {
        OwnedTarget::Channel(id) => Target::Channel(id),
        OwnedTarget::New(label) => Target::New(label),
    };
    channels::push(auth, file_id, target, expected, file, bytes).await
}

/// One game's remote: its playthrough, or plain saves.
pub(crate) enum GameRemote {
    Plain(Romm),
    Channel(ChannelRemote),
}

impl Remote for GameRemote {
    async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String> {
        match self {
            Self::Plain(r) => r.list(rom_id).await,
            Self::Channel(r) => r.list(rom_id).await,
        }
    }
    async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String> {
        match self {
            Self::Plain(r) => r.fetch(save).await,
            Self::Channel(r) => r.fetch(save).await,
        }
    }
    async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String> {
        match self {
            Self::Plain(r) => r.store(rom_id, file, bytes).await,
            Self::Channel(r) => r.store(rom_id, file, bytes).await,
        }
    }
    fn can_be_gone(&self, rom_id: i64, file: &str) -> bool {
        match self {
            Self::Plain(_) => true,
            Self::Channel(r) => r.can_be_gone(rom_id, file),
        }
    }
    fn wants(&self, rom_id: i64, file: &str) -> bool {
        match self {
            Self::Plain(_) => false,
            Self::Channel(r) => r.wants(rom_id, file),
        }
    }
}

/// The remote a game's saves sync with.
pub(crate) async fn remote_for(auth: &RommAuth, root: &Path, rom: &Rom) -> Result<GameRemote, String> {
    let plain = || GameRemote::Plain(Romm(auth.clone()));
    let Some(file_id) = file_id(auth, root, rom).await? else { return Ok(plain()) };
    let Some(list) = channels::list(auth, file_id).await? else { return Ok(plain()) };
    let picked = load(root).get(&rom.id).and_then(|e| e.channel.clone());
    if picked.as_ref().is_some_and(|id| !list.iter().any(|c| &c.id == id)) {
        return Err("The selected channel is no longer available. Choose a channel in the game's saves.".into());
    }
    let channel = chosen(&list, picked.as_deref()).cloned();
    let local = saves::local_files(&saves::game_dir(root, rom));
    let current = channel.as_ref().and_then(|c| c.current.as_ref()?.as_remote_save(rom.id)).map(|s| s.file_name);
    let archive = archive_of(local.keys(), current.as_ref());
    if local.len() > 1 && archive.is_none() {
        if picked.is_none() { return Ok(plain()); }
        return Err("This game has several save files. Keep one active save format before syncing a channel.".into());
    }
    let plain_until_first_push = channel.as_ref().is_none_or(|c| c.label == DEFAULT_LABEL && c.current.is_none());
    Ok(GameRemote::Channel(ChannelRemote { auth: auth.clone(), file_id, channel: Mutex::new(channel), plain_until_first_push, archive, implicit: picked.is_none() }))
}

// ---------- Commands ----------

/// One playthrough, as the game's info lists it.
#[derive(Debug, Clone, Serialize)]
pub struct PlaythroughView {
    pub id: String,
    pub label: String,
    /// Unix seconds of its latest save, if it has one.
    pub saved_at: Option<i64>,
    /// Snapshots (versions) RomM keeps for it.
    pub versions: u64,
    pub active: bool,
    pub saves: Vec<ChannelSaveView>,
    /// Why its older versions can't be listed right now; the playthrough itself can be used.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChannelSaveView {
    pub id: i64,
    pub file_name: String,
    pub size: u64,
    pub updated_at: String,
    pub current: bool,
}

fn save_view(snapshot: &channels::Snapshot, current: Option<i64>) -> Option<ChannelSaveView> {
    let save = snapshot.save.as_ref()?;
    Some(ChannelSaveView { id: snapshot.id, file_name: channels::untagged(&save.file_name), size: save.file_size_bytes, updated_at: snapshot.created_at.clone(), current: current == Some(snapshot.id) })
}

/// The RomM game and ROM file behind a game, when its saves can use playthroughs.
async fn target(lib: &Library, id: &str) -> Result<Option<(RommAuth, PathBuf, Rom, i64)>, String> {
    if !lib.saves_on_romm() {
        return Ok(None);
    }
    let Some(rom) = saves::synced_rom(lib, id).await? else { return Ok(None) };
    let auth = lib.romm_auth().await?;
    let root = lib.folder(Place::Saves);
    let Some(file_id) = file_id(&auth, &root, &rom).await? else { return Ok(None) };
    Ok(Some((auth, root, rom, file_id)))
}

/// A game's playthroughs. None: its saves can't use them (no RomM, a server before 5.5, a game
/// without a file).
#[tauri::command]
pub async fn playthroughs(lib: State<'_, Library>, id: String) -> Result<Option<Vec<PlaythroughView>>, String> {
    let Some((auth, root, rom, file_id)) = target(&lib, &id).await? else { return Ok(None) };
    let picked = load(&root).get(&rom.id).and_then(|e| e.channel.clone());
    views(&auth, file_id, picked).await
}

async fn views(auth: &RommAuth, file_id: i64, picked: Option<String>) -> Result<Option<Vec<PlaythroughView>>, String> {
    let Some(list) = channels::list(auth, file_id).await? else { return Ok(None) };
    let active = chosen(&list, picked.as_deref()).map(|c| c.id.clone());
    let mut views = Vec::new();
    let histories = futures_util::future::join_all(list.iter().map(|c| channels::history(auth, &c.id))).await;
    for (c, history) in list.iter().zip(histories) {
        // One history RomM can't give must not hide the playthroughs: its current save shows.
        let (mut history, problem) = match history {
            Ok(history) => (history, None),
            Err(e) => {
                log::warn!("history of playthrough {}: {e}", c.label);
                (Vec::new(), Some(e))
            }
        };
        if let Some(current) = &c.current {
            if !history.iter().any(|s| s.id == current.id) { history.insert(0, current.clone()); }
        }
        views.push(PlaythroughView {
            id: c.id.clone(), label: c.label.clone(),
            saved_at: c.current.as_ref().and_then(|s| romm::parse_time(&s.created_at)),
            versions: c.snapshot_count,
            problem,
            active: active.as_deref() == Some(c.id.as_str()),
            saves: history.iter().filter_map(|s| save_view(s, c.current_snapshot_id.or_else(|| c.current.as_ref().map(|s| s.id)))).collect(),
        });
    }
    // Before its first save RomM may have no "default" channel yet: it is still the one in use.
    if !list.iter().any(|c| c.label == DEFAULT_LABEL) {
        views.insert(0, PlaythroughView { id: String::new(), label: DEFAULT_LABEL.into(), saved_at: None, versions: 0, active: picked.is_none(), saves: Vec::new(), problem: None });
    }
    Ok(Some(views))
}

/// Plays a game's saves from another of its playthroughs from now on.
#[tauri::command]
pub async fn use_playthrough(app: AppHandle, lib: State<'_, Library>, id: String, channel: String) -> Result<saves::Report, String> {
    switch::switch(&app, &lib, &id, if channel.is_empty() { To::Default } else { To::Channel(channel) }).await
}

/// Starts a new, empty playthrough of a game and switches to it.
#[tauri::command]
pub async fn new_playthrough(app: AppHandle, lib: State<'_, Library>, id: String, label: String) -> Result<saves::Report, String> {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 50 {
        return Err("Give the playthrough a name of up to 50 characters".into());
    }
    switch::switch(&app, &lib, &id, To::New(label.into())).await
}

#[cfg(test)]
mod tests;
