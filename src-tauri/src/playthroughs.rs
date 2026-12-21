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

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::config::RommAuth;
use crate::library::Library;
use crate::locks::MutexExt;
use crate::romm::{self, RemoteSave, Rom};
use crate::romm_channels::{self as channels, Channel, Pushed, Target, DEFAULT_LABEL};
use crate::saves::{self, Remote, Romm};
use crate::storage::Place;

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
/// older copies.
fn beside(current: Option<RemoteSave>, plain: Vec<RemoteSave>, archive: Option<&str>) -> Vec<RemoteSave> {
    let Some(current) = current else { return plain };
    let others = plain.into_iter().filter(|s| archive.is_some_and(|a| s.file_name != a) && s.file_name != current.file_name);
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
    let Some(list) = channels::list(&auth, file_id).await? else { return Ok(None) };
    let picked = load(&root).get(&rom.id).and_then(|e| e.channel.clone());
    let active = chosen(&list, picked.as_deref()).map(|c| c.id.clone());
    let mut views = Vec::new();
    for c in &list {
        let mut history = channels::history(&auth, &c.id).await?;
        if let Some(current) = &c.current {
            if !history.iter().any(|s| s.id == current.id) { history.insert(0, current.clone()); }
        }
        views.push(PlaythroughView {
            id: c.id.clone(), label: c.label.clone(),
            saved_at: c.current.as_ref().and_then(|s| romm::parse_time(&s.created_at)),
            versions: c.snapshot_count,
            active: active.as_deref() == Some(c.id.as_str()),
            saves: history.iter().filter_map(|s| save_view(s, c.current_snapshot_id.or_else(|| c.current.as_ref().map(|s| s.id)))).collect(),
        });
    }
    // Before its first save RomM may have no "default" channel yet: it is still the one in use.
    if !list.iter().any(|c| c.label == DEFAULT_LABEL) {
        views.insert(0, PlaythroughView { id: String::new(), label: DEFAULT_LABEL.into(), saved_at: None, versions: 0, active: picked.is_none(), saves: Vec::new() });
    }
    Ok(Some(views))
}

/// Switches a game to another playthrough: this device's save is synced into the current one
/// first, then set aside into the backups, and the other playthrough's save comes down (none
/// for a new one: the game starts fresh).
async fn switch(app: &AppHandle, lib: &Library, id: &str, channel: Option<String>) -> Result<saves::Report, String> {
    let _guard = saves::SYNC_LOCK.lock().await;
    let launcher = app.state::<crate::launcher::Launcher>();
    if launcher.is_playing() || launcher.records.get(id).pending_sync.is_some() {
        return Err("Finish playing and let the current save sync before changing channels.".into());
    }
    let Some((auth, root, rom, file_id)) = target(lib, id).await? else { return Err("This game's saves don't use channels".into()) };
    let list = channels::list(&auth, file_id).await?.ok_or("This RomM server doesn't support channels")?;
    if channel.as_ref().is_some_and(|id| !list.iter().any(|c| &c.id == id)) {
        return Err("That channel is no longer available".into());
    }
    let entries_before = load(&root);
    let previous = entries_before.get(&rom.id).and_then(|e| e.channel.as_deref());
    // If a server channel was deleted, preserve its local copy in backups and let the
    // player explicitly choose another. Never upload that copy into a fallback channel.
    if previous.is_none_or(|id| list.iter().any(|c| c.id == id)) {
        let before = saves::sync_games_locked(lib, vec![rom.clone()], Default::default()).await?;
        if let Some(e) = before.errors.first() { return Err(format!("This channel's save could not sync first: {e}")); }
        if !before.conflicts.is_empty() || !before.gone_from_romm.is_empty() {
            return Err("Choose what happens to this channel's save first (Play asks), then switch.".into());
        }
    }
    if lib.moving.load(std::sync::atomic::Ordering::SeqCst) { return Err("A storage folder is being moved. Try again when it is done.".into()); }
    let records_before = saves::load_records(&root);
    let mut copies = Vec::new();
    for (name, path) in saves::local_files(&saves::game_dir(&root, &rom)) {
        copies.push((name, std::fs::read(path).map_err(|e| e.to_string())?));
    }
    let result = async {
        saves::set_aside(&root, &rom)?;
        saves::forget_records(&root, rom.id)?;
        let mut entries = entries_before.clone();
        entries.entry(rom.id).or_default().channel = channel;
        store(&root, &entries)?;
        let report = saves::sync_games_locked(lib, vec![rom.clone()], Default::default()).await?;
        if let Some(error) = report.errors.first() { return Err(error.clone()); }
        Ok(report)
    }.await;
    match result {
        Ok(report) => { let _ = app.emit("saves-synced", &report); Ok(report) }
        Err(error) => {
            // A failed download or metadata write leaves the previous channel playable.
            saves::set_aside(&root, &rom)?;
            for (name, bytes) in copies { saves::write_atomic(&saves::game_dir(&root, &rom).join(name), &bytes)?; }
            store(&root, &entries_before)?;
            saves::save_records(&root, &records_before)?;
            Err(error)
        }
    }
}

/// Plays a game's saves from another of its playthroughs from now on.
#[tauri::command]
pub async fn use_playthrough(app: AppHandle, lib: State<'_, Library>, id: String, channel: String) -> Result<saves::Report, String> {
    switch(&app, &lib, &id, (!channel.is_empty()).then_some(channel)).await
}

/// Starts a new, empty playthrough of a game and switches to it.
#[tauri::command]
pub async fn new_playthrough(app: AppHandle, lib: State<'_, Library>, id: String, label: String) -> Result<saves::Report, String> {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 50 {
        return Err("Give the playthrough a name of up to 50 characters".into());
    }
    let Some((auth, _, _, file_id)) = target(&lib, &id).await? else { return Err("This game's saves don't use playthroughs".into()) };
    let made = channels::create(&auth, file_id, label).await?;
    switch(&app, &lib, &id, Some(made.id)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: &str, label: &str) -> Channel {
        Channel { id: id.into(), label: label.into(), current_snapshot_id: None, current: None, snapshot_count: 0, is_own: true }
    }

    fn save(name: &str) -> RemoteSave {
        serde_json::from_value(serde_json::json!({ "id": 1, "rom_id": 7, "file_name": name, "file_size_bytes": 1, "updated_at": "2026-12-21T19:18:00Z" })).unwrap()
    }

    fn remote(current: Option<&str>, archive: Option<&str>) -> ChannelRemote {
        let current = current.map(|n| serde_json::from_value(serde_json::json!({ "id": 3, "created_at": "2026-12-21T19:18:00Z", "save": { "id": 4, "file_name": n } })).unwrap());
        let auth = serde_json::from_value(serde_json::json!({ "url": "http://127.0.0.1:9", "username": "", "access_expires_at": 0 })).unwrap();
        ChannelRemote { auth, file_id: 1, plain_until_first_push: current.is_none(), channel: Mutex::new(Some(Channel { current, ..channel("b", DEFAULT_LABEL) })), archive: archive.map(String::from), implicit: true }
    }

    const CARD: &str = "dusklight-card-a.romora-saves.zip";
    const RAW: &str = "01-GZ2E-gczelda2.gci";

    #[test]
    fn a_channel_is_for_the_archive_whatever_lies_beside_it() {
        let of = |local: &[&str], current: Option<&str>| {
            let local: Vec<String> = local.iter().map(|n| n.to_string()).collect();
            archive_of(local.iter(), current.map(String::from).as_ref())
        };
        assert_eq!(of(&[RAW, "01-GZ2E-gczelda2 [2026-12-15_22-16-30-182].gci", CARD], None).as_deref(), Some(CARD));
        assert_eq!(of(&[RAW], Some(CARD)).as_deref(), Some(CARD), "a device that doesn't have it yet");
        assert_eq!(of(&["Mario.eep", "Mario.mpk"], None), None);
        assert_eq!(of(&["other.romora-saves.zip", CARD], None), None, "two ports");

        let names = |v: Vec<RemoteSave>| v.into_iter().map(|s| s.file_name).collect::<Vec<_>>();
        let plain = || vec![save(CARD), save(RAW)];
        assert_eq!(names(beside(None, plain(), Some(CARD))), [CARD, RAW], "saves from before channels");
        assert_eq!(beside(Some(save(CARD)), plain(), Some(CARD)).len(), 2, "the channel's, not the plain copy too");
        assert_eq!(names(beside(Some(save("Game.sav")), vec![save("Game.srm")], None)), ["Game.sav"]);
    }

    #[test]
    fn an_empty_default_channel_wants_the_save_and_a_replaced_file_is_not_gone() {
        let empty = remote(None, Some(CARD));
        assert!(empty.wants(7, CARD) && !empty.wants(7, RAW));
        assert!(empty.can_be_gone(7, CARD));
        let full = remote(Some(CARD), Some(CARD));
        assert!(!full.wants(7, CARD) && !full.can_be_gone(7, RAW));
        // The raw file was the channel's save until the game packed its own.
        assert!(!remote(Some(RAW), Some(CARD)).can_be_gone(7, CARD));
        assert!(remote(Some("Game.sav"), None).can_be_gone(7, "Game.sav"));
    }

    /// A RomM with one empty default channel; notes what is uploaded where.
    fn server() -> (String, std::sync::Arc<Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let log = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = log.clone();
        std::thread::spawn(move || {
            let mut current = serde_json::Value::Null;
            for (n, stream) in listener.incoming().enumerate() {
                let mut stream = stream.unwrap();
                let (mut data, mut buf) = (Vec::new(), [0u8; 4096]);
                let text = loop {
                    let n = stream.read(&mut buf).unwrap();
                    data.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&data).into_owned();
                    let Some(head) = text.find("\r\n\r\n") else { assert!(n > 0); continue };
                    let size: usize = text[..head].lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                    let start = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
                    if data.len() >= start + size || n == 0 { break text; }
                };
                let line = text.lines().next().unwrap_or_default().to_string();
                let file = text.split("filename=\"").nth(1).and_then(|t| t.split('"').next()).unwrap_or_default().to_string();
                let at = format!("2026-12-21T19:18:{:02}Z", n % 60);
                let body = if line.starts_with("GET /api/roms/") {
                    serde_json::json!({ "files": [{ "id": 5, "file_name": "x" }] })
                } else if line.starts_with("GET /api/channels") {
                    serde_json::json!([{ "id": "c", "label": "default", "current": current, "current_snapshot_id": current["id"] }])
                } else if line.starts_with("POST /api/snapshots") {
                    seen.locked().push(format!("channel {file}"));
                    current = serde_json::json!({ "id": n, "created_at": at, "save": { "id": n, "file_name": file } });
                    current.clone()
                } else if line.starts_with("POST /api/saves") {
                    seen.locked().push(format!("plain {file}"));
                    serde_json::json!({ "id": n, "rom_id": 7, "file_name": file, "updated_at": at })
                } else {
                    serde_json::json!([])
                };
                let body = body.to_string();
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (url, log)
    }

    #[test]
    fn the_games_archive_reaches_its_channel_with_raw_files_beside_it() {
        let root = std::env::temp_dir().join(format!("romora-channel-archive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rom: Rom = serde_json::from_value(serde_json::json!({ "id": 7, "name": "Zelda", "fs_name": "Zelda.iso", "platform_slug": "ngc" })).unwrap();
        let dir = saves::game_dir(&root, &rom);
        std::fs::create_dir_all(&dir).unwrap();
        for name in [RAW, "01-GZ2E-gczelda2 [2026-12-15_22-16-30-182].gci", CARD] { std::fs::write(dir.join(name), name).unwrap(); }
        let (url, log) = server();
        let auth: RommAuth = serde_json::from_value(serde_json::json!({ "url": url, "username": "", "access_token": "t", "access_expires_at": i64::MAX })).unwrap();
        let sync = || tauri::async_runtime::block_on(async {
            let remote = remote_for(&auth, &root, &rom).await.unwrap();
            saves::sync_rom(&remote, &root, &rom, &Default::default()).await.unwrap()
        });
        sync();
        let sent = log.locked().clone();
        assert_eq!(sent.iter().filter(|s| s.starts_with("channel ")).collect::<Vec<_>>(), [&format!("channel {CARD}")]);
        assert_eq!(sent.len(), 3);
        // Played: only the new archive goes up, and nothing is asked.
        std::fs::write(dir.join(CARD), b"more progress").unwrap();
        let r = sync();
        assert!(r.gone_from_romm.is_empty() && r.conflicts.is_empty() && r.errors.is_empty());
        assert_eq!(log.locked()[3..], [format!("channel {CARD}")]);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn the_picked_playthrough_else_default() {
        let list = [channel("a", "100%"), channel("b", DEFAULT_LABEL)];
        assert_eq!(chosen(&list, Some("a")).unwrap().id, "a");
        assert_eq!(chosen(&list, None).unwrap().id, "b");
        // A deleted channel must never redirect uploads to default.
        assert!(chosen(&list, Some("gone")).is_none());
        assert!(chosen(&[channel("a", "100%")], None).is_none());
    }
}
