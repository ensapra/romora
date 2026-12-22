//! Two-way game save sync with RomM, local backups, and the Saves tab's commands.
//!
//! Each game keeps its saves in `<saves folder>/<platform>/<rom name>/`, one file per save
//! (emulators are pointed there when a game launches). A sync compares every file there with
//! the saves RomM has for that game, by file name, and moves each one whichever way
//! [`sync::decide`] says. Anything about to be replaced is copied to a backup first.
//!
//! What both sides held after the last sync is remembered in `<saves folder>/.romora/sync.json`,
//! and backups live in `<saves folder>/.romora/backups/`, so they move with the folder.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::library::{sanitize, Library};
use crate::romm::{self, RemoteSave, Rom};
use crate::storage::Place;
use crate::sync::{decide, Keep, SaveState, SyncAction};

/// Backups kept per save file unless Settings says otherwise; older ones are removed.
pub const BACKUPS_PER_FILE: usize = 10;
/// Backups kept per save file now (Settings > Saves). Each save file, so each emulator's
/// format of a game's save, has its own backups.
static BACKUPS_KEPT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(BACKUPS_PER_FILE);

fn backups_kept() -> usize {
    BACKUPS_KEPT.load(std::sync::atomic::Ordering::Relaxed).max(1)
}

/// Takes the backup count from the settings before saves are synced, restored or switched.
fn apply_backup_limit(lib: &Library) {
    BACKUPS_KEPT.store(lib.settings().backups_kept(), std::sync::atomic::Ordering::Relaxed);
}
pub(crate) const META_DIR: &str = ".romora";

/// One sync at a time, so a game closing during a manual sync can't race it.
pub(crate) static SYNC_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What both sides held after the last sync of one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub sha1: String,
    /// RomM's `updated_at` for that version, so an unchanged remote save needs no download.
    pub remote_updated_at: String,
    /// The player kept this save on this device only (it was gone from RomM): it is not
    /// uploaded again and not asked about again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local_only: bool,
}

type Records = BTreeMap<String, Record>;

fn record_key(rom_id: i64, file: &str) -> String {
    format!("{rom_id}/{file}")
}

fn meta_dir(saves_root: &Path) -> PathBuf {
    saves_root.join(META_DIR)
}

pub(crate) fn load_records(saves_root: &Path) -> Records {
    std::fs::read_to_string(meta_dir(saves_root).join("sync.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub(crate) fn save_records(saves_root: &Path, records: &Records) -> Result<(), String> {
    let dir = meta_dir(saves_root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(records).map_err(|e| e.to_string())?;
    write_atomic(&dir.join("sync.json"), text.as_bytes())
}

/// Forgets what one game's saves held at their last sync (a new playthrough starts afresh).
pub(crate) fn forget_records(saves_root: &Path, rom_id: i64) -> Result<(), String> {
    let mut records = load_records(saves_root);
    let prefix = format!("{rom_id}/");
    records.retain(|k, _| !k.starts_with(&prefix));
    save_records(saves_root, &records)
}

/// Moves a game's save files on this device into its backups (never just deleted), so another
/// playthrough's save can take their place.
pub(crate) fn set_aside(saves_root: &Path, rom: &Rom) -> Result<usize, String> {
    let files = local_files(&game_dir(saves_root, rom));
    for (name, path) in &files {
        let bytes = std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        backup(saves_root, rom.id, name, Origin::Device, &bytes)?;
        std::fs::remove_file(path).map_err(|e| format!("Could not move {} to backups: {e}", path.display()))?;
    }
    Ok(files.len())
}

/// Writes next to the target then renames, so a crash never leaves half a save.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("bad save path")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let tmp = dir.join(format!(".{}.romora-tmp", path.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not replace {}: {e}", path.display()))
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    sha1_smol::Sha1::from(bytes).digest().to_string()
}

fn mtime(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Where a RomM game's saves live on this device.
pub fn game_dir(saves_root: &Path, rom: &Rom) -> PathBuf {
    saves_root.join(sanitize(&rom.platform_slug)).join(crate::sources::save_folder_name(&rom.fs_name, rom.has_multiple_files))
}

/// Save files directly inside a game's folder. Hidden and temporary files are skipped.
pub(crate) fn local_files(dir: &Path) -> BTreeMap<String, PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return BTreeMap::new() };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let skip = name.starts_with('.') || name.ends_with(".tmp") || name.ends_with(".bak");
            (!skip).then(|| (name, e.path()))
        })
        .collect()
}

/// The newest RomM save for each file name, keyed by the name it gets on this device, so a
/// remote name with characters the disk can't hold still pairs with its local file.
fn newest_by_name(remote: Vec<RemoteSave>) -> BTreeMap<String, RemoteSave> {
    let mut out: BTreeMap<String, RemoteSave> = BTreeMap::new();
    for s in remote {
        let name = sanitize(&s.file_name);
        let newer = out.get(&name).is_none_or(|old| {
            romm::parse_time(&s.updated_at).unwrap_or(0) > romm::parse_time(&old.updated_at).unwrap_or(0)
        });
        if newer {
            out.insert(name, s);
        }
    }
    out
}

// ---------- One save per game ----------

/// Battery-save file types that hold the same in-game save, written by different emulators
/// (mGBA `.sav`, RetroArch `.srm`, BizHawk `.SaveRAM`, DeSmuME `.dsv`). Two of these for one
/// game are two copies of one save, so only one is kept. Types that sit next to each other
/// on purpose (`.rtc` clocks, N64 `.eep` + `.mpk`) are left out.
const SAVE_FORMATS: &[&str] = &["sav", "srm", "saveram", "dsv"];

/// Which save a file is a copy of: its lower-case name without the extension, when it is a
/// battery save. Files with the same slot are the same save in different formats.
pub(crate) fn save_slot(name: &str) -> Option<String> {
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && SAVE_FORMATS.contains(&ext.to_ascii_lowercase().as_str())).then(|| stem.to_lowercase())
}

/// File names that lost to a newer copy of the same save in another format, on the device or
/// on RomM. Within a slot, the most recently changed file wins; on a tie, one on this device.
fn superseded(local: &BTreeMap<String, PathBuf>, remote: &BTreeMap<String, RemoteSave>, kept: &BTreeSet<String>) -> BTreeSet<String> {
    let mut slots: BTreeMap<String, Vec<(i64, bool, &String)>> = BTreeMap::new();
    for name in local.keys().chain(remote.keys()).collect::<BTreeSet<_>>() {
        // Saves the player kept next to a converted copy sync as their own save.
        if kept.contains(name) {
            continue;
        }
        let Some(slot) = save_slot(name) else { continue };
        let device = local.get(name).and_then(|p| std::fs::metadata(p).ok()).map(|m| mtime(&m));
        let romm = remote.get(name).and_then(|r| romm::parse_time(&r.updated_at));
        let time = device.into_iter().chain(romm).max().unwrap_or(0);
        slots.entry(slot).or_default().push((time, device.is_some(), name));
    }
    let mut out = BTreeSet::new();
    for mut files in slots.into_values().filter(|f| f.len() > 1) {
        files.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(b.2)));
        out.extend(files.into_iter().skip(1).map(|(_, _, n)| n.clone()));
    }
    out
}

/// True while a save sync is running, so the saves folder is not moved under it.
pub fn syncing() -> bool {
    SYNC_LOCK.try_lock().is_err()
}

// ---------- Backups ----------

/// Which side a backup was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Device,
    Romm,
}

fn backup_dir(saves_root: &Path, rom_id: i64, file: &str) -> PathBuf {
    meta_dir(saves_root).join("backups").join(rom_id.to_string()).join(sanitize(file))
}

/// Copies `bytes` into the backups and drops the oldest beyond the backups kept per file.
pub(crate) fn backup(saves_root: &Path, rom_id: i64, file: &str, origin: Origin, bytes: &[u8]) -> Result<(), String> {
    backup_into(&backup_dir(saves_root, rom_id, file), origin, bytes, backups_kept())
}

/// Copies `bytes` into one file's backup folder, keeping the newest `keep`.
fn backup_into(dir: &Path, origin: Origin, bytes: &[u8], keep: usize) -> Result<(), String> {
    let tag = match origin {
        Origin::Device => "device",
        Origin::Romm => "romm",
    };
    let mut name = format!("{}-{tag}", romm::now());
    // Two backups in the same second keep both.
    let mut n = 1;
    while dir.join(&name).exists() {
        n += 1;
        name = format!("{}-{tag}-{n}", romm::now());
    }
    write_atomic(&dir.join(name), bytes)?;
    prune_backups(dir, keep.max(1));
    Ok(())
}

/// Where a game's saves that stay on this device (no RomM) keep their backups: inside the
/// game's save folder, hidden, so neither sync nor an emulator ever reads them.
pub const LOCAL_BACKUPS: &str = ".romora-backups";

/// Keeps `bytes`, a save about to be replaced, as a new file in the game's own backups (the
/// newest ones up to Settings › Saves' count stay).
pub fn back_up_beside(save_dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let dir = save_dir.join(LOCAL_BACKUPS).join(sanitize(name));
    let latest = backup_files(&dir).first().and_then(|(_, _, path)| std::fs::read(path).ok());
    if latest.as_deref() == Some(bytes) { return Ok(()); }
    backup_into(&dir, Origin::Device, bytes, backups_kept())
}

/// Keeps the latest local save available for recovery, including when RomM is offline.
/// Identical saves do not consume additional backup slots.
fn checkpoint_local(dir: &Path) -> Result<(), String> {
    for (name, path) in local_files(dir) {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let latest = backup_files(&dir.join(LOCAL_BACKUPS).join(sanitize(&name))).first()
            .and_then(|(_, _, path)| std::fs::read(path).ok());
        if latest.as_deref() != Some(bytes.as_slice()) { back_up_beside(dir, &name, &bytes)?; }
    }
    Ok(())
}

/// The game's save files as they were before a game ran: once the game's newer saves replace
/// them, the old ones go to the backups, as RomM sync does with a replaced save.
pub struct LocalCopies {
    dir: PathBuf,
    files: BTreeMap<String, Vec<u8>>,
}

impl LocalCopies {
    pub fn take(dir: &Path) -> Self {
        let files = local_files(dir).into_iter().filter_map(|(name, path)| Some((name, std::fs::read(path).ok()?))).collect();
        Self { dir: dir.to_path_buf(), files }
    }

    /// Backs up each file whose content changed since `take`. Returns how many.
    pub fn back_up_replaced(self) -> Result<usize, String> {
        let mut n = 0;
        for (name, before) in &self.files {
            let replaced = std::fs::read(self.dir.join(name)).map_or(true, |now| &now != before);
            if replaced {
                back_up_beside(&self.dir, name, before)?;
                n += 1;
            }
        }
        Ok(n)
    }
}

fn backup_files(dir: &Path) -> Vec<(i64, Origin, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut list: Vec<(i64, Origin, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let mut parts = name.split('-');
            let time: i64 = parts.next()?.parse().ok()?;
            let origin = match parts.next()? {
                "device" => Origin::Device,
                "romm" => Origin::Romm,
                _ => return None,
            };
            Some((time, origin, e.path()))
        })
        .collect();
    // Newest first; the name breaks ties between backups made in the same second.
    list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.2.cmp(&a.2)));
    list
}

fn prune_backups(dir: &Path, keep: usize) {
    for (_, _, path) in backup_files(dir).into_iter().skip(keep) {
        let _ = std::fs::remove_file(path);
    }
}

// ---------- Sync ----------

#[derive(Debug, Clone, Serialize)]
pub struct Conflict {
    pub game_id: String,
    pub game: String,
    pub file_name: String,
    /// Unix seconds.
    pub device_modified: i64,
    pub romm_modified: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub uploaded: Vec<String>,
    pub downloaded: Vec<String>,
    /// Both sides changed: the player chooses which to keep.
    pub conflicts: Vec<Conflict>,
    /// Saves RomM had after the last sync and no longer has: the player chooses whether to
    /// upload them again or keep them on this device only.
    pub gone_from_romm: Vec<Conflict>,
    /// Games whose sync failed, with the reason.
    pub errors: Vec<String>,
    /// Older copies of a save in another emulator's format, moved to the backups so each game
    /// keeps a single save.
    pub superseded: Vec<String>,
}

impl Report {
    fn merge(&mut self, other: Report) {
        self.uploaded.extend(other.uploaded);
        self.downloaded.extend(other.downloaded);
        self.conflicts.extend(other.conflicts);
        self.gone_from_romm.extend(other.gone_from_romm);
        self.errors.extend(other.errors);
        self.superseded.extend(other.superseded);
    }
}

/// Talks to RomM for one sync. A trait so the sync can be tested without a server.
#[allow(async_fn_in_trait)]
pub trait Remote {
    async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String>;
    async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String>;
    async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String>;
    /// Whether a synced file RomM no longer lists was deleted there, so the player is asked.
    fn can_be_gone(&self, _rom_id: i64, _file: &str) -> bool {
        true
    }
    /// Whether a file already the same on RomM still has to go up: its channel is empty.
    fn wants(&self, _rom_id: i64, _file: &str) -> bool {
        false
    }
}

pub(crate) struct Romm(pub crate::config::RommAuth);

impl Remote for Romm {
    async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String> {
        romm::list_saves(&self.0, Some(rom_id)).await
    }
    async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String> {
        romm::download_save(&self.0, save).await
    }
    async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String> {
        romm::upload_save(&self.0, rom_id, None, file, bytes).await
    }
}

/// Hears about each save sent to or brought from RomM, so Downloads can show it.
pub trait Transfers: Sync {
    fn started(&self, game_id: &str, game: &str, file: &str, upload: bool, size: u64);
    fn finished(&self, game_id: &str, file: &str, result: &Result<(), String>);
}

/// Nobody listening (tests, background checks).
pub struct NoTransfers;

impl Transfers for NoTransfers {
    fn started(&self, _: &str, _: &str, _: &str, _: bool, _: u64) {}
    fn finished(&self, _: &str, _: &str, _: &Result<(), String>) {}
}

/// Shows each transfer in Downloads (kind "save").
struct InDownloads<'a>(&'a AppHandle);

impl Transfers for InDownloads<'_> {
    fn started(&self, game_id: &str, game: &str, file: &str, upload: bool, size: u64) {
        let step = if upload { crate::downloads::Step::Upload } else { crate::downloads::Step::Download };
        self.0.state::<crate::downloads::Downloads>().save_started(game_id, game, file, step, size);
    }
    fn finished(&self, game_id: &str, file: &str, result: &Result<(), String>) {
        self.0.state::<crate::downloads::Downloads>().save_finished(game_id, file, result);
    }
}

/// Syncs every save file of one game. `answers` holds the player's choice for files they
/// were asked about (a conflict, or a save gone from RomM).
pub async fn sync_rom(
    remote: &impl Remote,
    saves_root: &Path,
    rom: &Rom,
    answers: &HashMap<String, Keep>,
) -> Result<Report, String> {
    sync_rom_reporting(remote, saves_root, rom, answers, &NoTransfers).await
}

/// `sync_rom`, telling `transfers` about each save sent or brought.
pub async fn sync_rom_reporting(
    remote: &impl Remote,
    saves_root: &Path,
    rom: &Rom,
    answers: &HashMap<String, Keep>,
    transfers: &(dyn Transfers + Sync),
) -> Result<Report, String> {
    let dir = game_dir(saves_root, rom);
    let game_id = format!("romm:{}", rom.id);
    let game = rom.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| rom.fs_name.clone());
    let mut local = local_files(&dir);
    let mut remote_saves = newest_by_name(remote.list(rom.id).await?);
    let mut records = load_records(saves_root);
    let mut report = Report::default();

    // One save per game: an older copy in another emulator's format is set aside (into the
    // backups, never just deleted) and is not synced, so it can't come back as a second save.
    for name in superseded(&local, &remote_saves, &crate::save_formats::kept(&dir)) {
        remote_saves.remove(&name);
        let Some(path) = local.remove(&name) else { continue };
        let bytes = std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        backup(saves_root, rom.id, &name, Origin::Device, &bytes)?;
        std::fs::remove_file(&path).map_err(|e| format!("Could not move {} to backups: {e}", path.display()))?;
        report.superseded.push(format!("{game}: {name}"));
    }

    let names: BTreeSet<&String> = local.keys().chain(remote_saves.keys()).collect();
    for name in names {
        let key = record_key(rom.id, name);
        let record = records.get(&key).cloned();

        let local_bytes = match local.get(name) {
            Some(p) => Some(std::fs::read(p).map_err(|e| format!("Could not read {}: {e}", p.display()))?),
            None => None,
        };
        let local_state = match (local.get(name), &local_bytes) {
            (Some(p), Some(b)) => Some(SaveState {
                sha1: sha1_hex(b),
                modified: std::fs::metadata(p).map(|m| mtime(&m)).unwrap_or(0),
            }),
            _ => None,
        };

        // An unchanged remote save is known by its timestamp; anything else is fetched to hash.
        let r = remote_saves.get(name);
        let mut remote_bytes: Option<Vec<u8>> = None;
        let remote_state = match r {
            None => None,
            Some(r) => {
                let sha1 = match &record {
                    Some(rec) if rec.remote_updated_at == r.updated_at => rec.sha1.clone(),
                    _ => {
                        let b = remote.fetch(r).await?;
                        let h = sha1_hex(&b);
                        remote_bytes = Some(b);
                        h
                    }
                };
                Some(SaveState { sha1, modified: romm::parse_time(&r.updated_at).unwrap_or(0) })
            }
        };

        let keep = answers.get(name.as_str()).copied();
        let last = record.as_ref().map(|r| r.sha1.as_str());
        let local_only = record.as_ref().is_some_and(|r| r.local_only);
        let asked = |romm_modified: i64| Conflict {
            game_id: game_id.clone(),
            game: game.clone(),
            file_name: name.clone(),
            device_modified: local_state.as_ref().map(|s| s.modified).unwrap_or(0),
            romm_modified,
        };
        let mut action = decide(local_state.as_ref(), remote_state.as_ref(), last, local_only, keep);
        let unchanged = local_state.as_ref().is_some_and(|l| last == Some(l.sha1.as_str()));
        if action == SyncAction::AskRemoved && !remote.can_be_gone(rom.id, name) {
            action = if unchanged { SyncAction::Nothing } else { SyncAction::Upload };
        } else if action == SyncAction::Nothing && local_state.is_some() && remote_state.is_some() && remote.wants(rom.id, name) {
            action = SyncAction::Upload;
        }
        match action {
            SyncAction::Nothing => {
                if let (Some(l), Some(r)) = (&local_state, r) {
                    records.insert(key, Record { sha1: l.sha1.clone(), remote_updated_at: r.updated_at.clone(), local_only: false });
                }
            }
            SyncAction::KeepHere => {
                let sha1 = local_state.as_ref().map(|s| s.sha1.clone()).unwrap_or_default();
                records.insert(key, Record { sha1, remote_updated_at: String::new(), local_only: true });
            }
            SyncAction::AskRemoved => report.gone_from_romm.push(asked(0)),
            SyncAction::Upload => {
                let bytes = local_bytes.expect("upload has a local file");
                transfers.started(&game_id, &game, name, true, bytes.len() as u64);
                let sha1 = local_state.as_ref().map(|s| s.sha1.clone()).unwrap_or_default();
                let done: Result<String, String> = async {
                    if let Some(r) = r.filter(|_| remote_state.as_ref().map(|s| &s.sha1) != local_state.as_ref().map(|s| &s.sha1)) {
                        let old = match remote_bytes.take() {
                            Some(b) => b,
                            None => remote.fetch(r).await?,
                        };
                        backup(saves_root, rom.id, name, Origin::Romm, &old)?;
                    }
                    Ok(remote.store(rom.id, name, bytes).await?.updated_at)
                }
                .await;
                transfers.finished(&game_id, name, &done.as_ref().map(drop).map_err(Clone::clone));
                records.insert(key, Record { sha1, remote_updated_at: done?, local_only: false });
                report.uploaded.push(format!("{game}: {name}"));
            }
            SyncAction::Download => {
                let r = r.expect("download has a remote save");
                transfers.started(&game_id, &game, name, false, 0);
                let done: Result<Vec<u8>, String> = async {
                    let bytes = match remote_bytes.take() {
                        Some(b) => b,
                        None => remote.fetch(r).await?,
                    };
                    if let Some(old) = &local_bytes {
                        backup(saves_root, rom.id, name, Origin::Device, old)?;
                    }
                    write_atomic(&dir.join(sanitize(name)), &bytes)?;
                    Ok(bytes)
                }
                .await;
                transfers.finished(&game_id, name, &done.as_ref().map(drop).map_err(Clone::clone));
                let bytes = done?;
                records.insert(key, Record { sha1: sha1_hex(&bytes), remote_updated_at: r.updated_at.clone(), local_only: false });
                report.downloaded.push(format!("{game}: {name}"));
            }
            SyncAction::AskPlayer => report.conflicts.push(asked(remote_state.as_ref().map(|s| s.modified).unwrap_or(0))),
        }
        // Keep progress even if a later file fails.
        save_records(saves_root, &records)?;
    }
    Ok(report)
}

pub(crate) async fn sync_games(lib: &Library, roms: Vec<Rom>, answers: HashMap<String, Keep>) -> Result<Report, String> {
    let _guard = SYNC_LOCK.lock().await;
    sync_games_locked(lib, roms, answers).await
}

/// The caller holds SYNC_LOCK, including across channel switches.
pub(crate) async fn sync_games_locked(lib: &Library, roms: Vec<Rom>, answers: HashMap<String, Keep>) -> Result<Report, String> {
    apply_backup_limit(lib);
    if lib.moving.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("A storage folder is being moved. Saves will sync when it is done.".into());
    }
    let auth = lib.romm_auth().await?;
    let root = lib.folder(Place::Saves);
    let mut report = Report::default();
    for rom in roms {
        // The game's playthrough on servers with channels (RomM 5.5+), else plain saves.
        let synced = match crate::playthroughs::remote_for(&auth, &root, &rom).await {
            Ok(remote) => sync_rom_reporting(&remote, &root, &rom, &answers, &InDownloads(&lib.app_handle)).await,
            Err(e) => Err(e),
        };
        match synced {
            Ok(r) => report.merge(r),
            Err(e) => {
                let name = rom.name.clone().unwrap_or(rom.fs_name.clone());
                report.errors.push(format!("{name}: {e}"));
            }
        }
    }
    Ok(report)
}

async fn rom_for(lib: &Library, game_id: &str) -> Result<Rom, String> {
    lib.roms().await?;
    lib.rom(game_id)
}

/// The RomM game whose saves a game shares: itself, or a folder game's twin on RomM.
pub(crate) async fn synced_rom(lib: &Library, game_id: &str) -> Result<Option<Rom>, String> {
    if game_id.starts_with(crate::sources::romm::ID_PREFIX) {
        return rom_for(lib, game_id).await.map(Some);
    }
    match lib.source_for_game(game_id)? {
        crate::sources::Source::Folder(folder) => {
            let entry = folder.entry(game_id)?;
            Ok(crate::sources::folder::romm_twin(lib, &entry).await)
        }
        _ => Ok(None),
    }
}

/// Call when a game closes (and before it starts): syncs its saves and tells the UI
/// with a `saves-synced` event. Nothing to do when saves stay in a folder, or for a folder
/// game RomM doesn't have.
pub async fn sync_game(app: &AppHandle, game_id: &str) -> Result<Report, String> {
    let lib = app.state::<Library>();
    {
        let _guard = SYNC_LOCK.lock().await;
        apply_backup_limit(&lib);
        if lib.moving.load(std::sync::atomic::Ordering::SeqCst) { return Err("A storage folder is being moved. Try again when it is done.".into()); }
        // Save-only library entries have no playable file; normal games always do.
        if let Ok(game) = lib.game_file(game_id).await { checkpoint_local(&game.save_dir)?; }
    }
    if !lib.saves_on_romm() {
        return Ok(Report::default());
    }
    let Some(rom) = synced_rom(&lib, game_id).await? else { return Ok(Report::default()) };
    let report = sync_games(&lib, vec![rom], HashMap::new()).await?;
    let _ = app.emit("saves-synced", &report);
    Ok(report)
}

/// Whether this device has a save in a game's save folder.
pub fn has_save(dir: &Path) -> bool {
    !local_files(dir).is_empty()
}

/// The file name of a game's most recent save: in `dir` on this device, else on RomM.
pub async fn latest_save(lib: &Library, game_id: &str, dir: &Path) -> Option<String> {
    let local = local_files(dir)
        .into_iter()
        .filter_map(|(name, path)| Some((std::fs::metadata(&path).ok().map(|m| mtime(&m))?, name)))
        .max()
        .map(|(_, name)| name);
    if local.is_some() || !lib.saves_on_romm() {
        return local;
    }
    let rom = synced_rom(lib, game_id).await.ok()??;
    let auth = lib.romm_auth().await.ok()?;
    let remote = crate::playthroughs::remote_for(&auth, &lib.folder(Place::Saves), &rom).await.ok()?;
    let remote = newest_by_name(remote.list(rom.id).await.ok()?);
    remote.into_iter().max_by_key(|(_, s)| romm::parse_time(&s.updated_at).unwrap_or(0)).map(|(name, _)| name)
}

/// The folder a game's emulator or recomp should write its saves to.
pub async fn save_dir(lib: &Library, game_id: &str) -> Result<PathBuf, String> {
    Ok(lib.game_file(game_id).await?.save_dir)
}

// ---------- Commands ----------

/// The RomM game ID whose saves are shared by this game, if any.
#[tauri::command]
pub async fn romm_game_id(lib: State<'_, Library>, id: String) -> Result<Option<String>, String> {
    Ok(synced_rom(&lib, &id).await?.map(|rom| format!("romm:{}", rom.id)))
}

/// Syncs one game's saves now.
#[tauri::command]
pub async fn sync_game_saves(app: AppHandle, id: String) -> Result<Report, String> {
    sync_game(&app, &id).await
}

/// Settles a save the player was asked about (a conflict, or a save gone from RomM). The copy
/// replaced is backed up first.
#[tauri::command]
pub async fn resolve_save_conflict(
    app: AppHandle,
    lib: State<'_, Library>,
    id: String,
    file_name: String,
    keep: Keep,
) -> Result<Report, String> {
    let rom = synced_rom(&lib, &id).await?.ok_or("This game's saves don't sync with RomM")?;
    let report = sync_games(&lib, vec![rom], HashMap::from([(file_name, keep)])).await?;
    let _ = app.emit("saves-synced", &report);
    Ok(report)
}

/// Makes one copy of a game's save (one emulator's format) the one in use: it comes to this
/// device as the newest file and is stored on RomM again as the newest, so the next sync keeps
/// it and sets the other formats aside (into the backups on this device; RomM keeps them).
async fn use_copy(remote: &impl Remote, saves_root: &Path, rom: &Rom, file: &str) -> Result<Vec<String>, String> {
    let name = sanitize(file);
    let saves = newest_by_name(remote.list(rom.id).await?);
    let chosen = saves.get(&name).ok_or("That save is no longer on RomM")?;
    let bytes = remote.fetch(chosen).await?;
    let target = game_dir(saves_root, rom).join(&name);
    if let Ok(current) = std::fs::read(&target) {
        if current != bytes {
            backup(saves_root, rom.id, &name, Origin::Device, &current)?;
        }
    }
    write_atomic(&target, &bytes)?;
    let _ = std::fs::File::options().write(true).open(&target).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    // The copies the player didn't pick go to the backups on this device right away.
    let mut set_aside = Vec::new();
    let slot = save_slot(&name);
    for (other, path) in local_files(&game_dir(saves_root, rom)) {
        if other != name && slot.is_some() && save_slot(&other) == slot {
            let old = std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
            backup(saves_root, rom.id, &other, Origin::Device, &old)?;
            std::fs::remove_file(&path).map_err(|e| format!("Could not move {} to backups: {e}", path.display()))?;
            set_aside.push(other);
        }
    }
    let stored = remote.store(rom.id, &name, bytes.clone()).await?;
    let mut records = load_records(saves_root);
    records.insert(record_key(rom.id, &name), Record { sha1: sha1_hex(&bytes), remote_updated_at: stored.updated_at, local_only: false });
    save_records(saves_root, &records)?;
    Ok(set_aside)
}

/// The player picked which copy of a game's save to play with.
#[tauri::command]
pub async fn use_save(app: AppHandle, lib: State<'_, Library>, id: String, file_name: String) -> Result<Report, String> {
    if let Ok(game) = lib.game_file(&id).await {
        if local_files(&game.save_dir).contains_key(&file_name) {
            let takes = crate::launcher::takes_saves(&app, &game).await;
            let archive = crate::launcher::save_archive(&app, &game).await;
            let rom = if lib.saves_on_romm() { synced_rom(&lib, &id).await.ok().flatten() } else { None };
            let names = {
                let _guard = SYNC_LOCK.lock().await;
                apply_backup_limit(&lib);
                if lib.moving.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err("A storage folder is being moved. Try again when it is done.".into());
                }
                use_local(&lib.folder(Place::Saves), &game.save_dir, &file_name, &game.path, &takes, archive.as_deref(), rom.as_ref().map(|r| r.id))?
            };
            // For a game with an archive, only what goes in at the next start changed.
            let Some(rom) = rom.filter(|_| archive.is_none()) else { return Ok(Report::default()) };
            let report = sync_games(&lib, vec![rom], names.into_iter().map(|n| (n, Keep::Device)).collect()).await?;
            let _ = app.emit("saves-synced", &report);
            return Ok(report);
        }
    }
    let rom = rom_for(&lib, &id).await?;
    let set_aside = {
        let _guard = SYNC_LOCK.lock().await;
        apply_backup_limit(&lib);
        if lib.moving.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("A storage folder is being moved. Try again when it is done.".into());
        }
        let remote = Romm(lib.romm_auth().await?);
        let set_aside = use_copy(&remote, &lib.folder(Place::Saves), &rom, &file_name).await?;
        crate::save_files::choose(&game_dir(&lib.folder(Place::Saves), &rom), &sanitize(&file_name))?;
        set_aside
    };
    let mut report = sync_games(&lib, vec![rom.clone()], HashMap::new()).await?;
    let game = rom.name.clone().unwrap_or(rom.fs_name.clone());
    report.superseded.extend(set_aside.into_iter().map(|f| format!("{game}: {f}")));
    let _ = app.emit("saves-synced", &report);
    Ok(report)
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupEntry {
    /// Path inside the backups folder; pass it back to `restore_save_backup`.
    pub id: String,
    pub game_id: String,
    pub game: String,
    pub file_name: String,
    pub origin: Origin,
    /// Unix seconds.
    pub created: i64,
    pub size: u64,
}

fn list_backup_entries(root: &Path, roms: &[Rom]) -> Vec<BackupEntry> {
    let base = meta_dir(root).join("backups");
    let mut out = Vec::new();
    let Ok(games) = std::fs::read_dir(&base) else { return out };
    for g in games.flatten() {
        let Ok(rom_id) = g.file_name().to_string_lossy().parse::<i64>() else { continue };
        let rom = roms.iter().find(|r| r.id == rom_id);
        let game = rom
            .and_then(|r| r.name.clone().filter(|n| !n.is_empty()).or(Some(r.fs_name.clone())))
            .unwrap_or_else(|| format!("Game {rom_id}"));
        let Ok(files) = std::fs::read_dir(g.path()) else { continue };
        for f in files.flatten() {
            let file_name = f.file_name().to_string_lossy().into_owned();
            for (created, origin, path) in backup_files(&f.path()) {
                let rel = path.strip_prefix(&base).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                out.push(BackupEntry {
                    id: rel,
                    game_id: format!("romm:{rom_id}"),
                    game: game.clone(),
                    file_name: file_name.clone(),
                    origin,
                    created,
                    size: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
                });
            }
        }
    }
    out.sort_by(|a, b| b.created.cmp(&a.created));
    out
}

/// Every backup on this device, newest first.
#[tauri::command]
pub async fn list_save_backups(lib: State<'_, Library>, id: Option<String>) -> Result<Vec<BackupEntry>, String> {
    let roms = lib.saved_roms().unwrap_or_default();
    let root = lib.folder(Place::Saves);
    let local = match id.as_deref() {
        Some(id) => lib.game_file(id).await.ok().map(|g| (id.to_string(), g)),
        None => None,
    };
    let twin = match id.as_deref() {
        Some(id) if lib.saves_on_romm() => synced_rom(&lib, id).await.ok().flatten(),
        _ => None,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut entries = list_backup_entries(&root, &roms);
        if let Some((id, game)) = local {
            let remote_id = twin.map(|r| format!("romm:{}", r.id)).unwrap_or_else(|| id.clone());
            entries.retain(|b| b.game_id == remote_id);
            for b in &mut entries { b.game_id = id.clone(); }
            let dir = game.save_dir.join(LOCAL_BACKUPS);
            if let Ok(files) = std::fs::read_dir(&dir) {
                for file in files.flatten() {
                    let name = file.file_name().to_string_lossy().into_owned();
                    for (created, origin, path) in backup_files(&file.path()) {
                        let rel = path.strip_prefix(&root).ok().map(|p| p.to_string_lossy().replace('\\', "/"));
                        if let Some(rel) = rel {
                            entries.push(BackupEntry { id: format!("local:{rel}"), game_id: id.clone(), game: game.title.clone(), file_name: name.clone(), origin, created, size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) });
                        }
                    }
                }
            }
        }
        entries.sort_by(|a, b| b.created.cmp(&a.created));
        entries
    }).await.map_err(|e| e.to_string())
}

/// Turns a backup id back into a path, refusing anything that leaves the backups folder.
fn backup_path(root: &Path, id: &str) -> Result<PathBuf, String> {
    let rel = Path::new(id);
    let parts: Vec<_> = rel.components().collect();
    if parts.len() != 3 || !parts.iter().all(|c| matches!(c, Component::Normal(_))) {
        return Err("Unknown backup".into());
    }
    Ok(meta_dir(root).join("backups").join(rel))
}

/// Puts a backup back as the game's current save on this device (backing up what was
/// there), then syncs so RomM gets it too.
#[tauri::command]
pub async fn restore_save_backup(app: AppHandle, lib: State<'_, Library>, id: String, game_id: Option<String>) -> Result<Report, String> {
    let root = lib.folder(Place::Saves);
    if let Some(rel) = id.strip_prefix("local:") {
        let game_id = game_id.ok_or("Choose the game for this backup")?;
        let game = lib.game_file(&game_id).await?;
        let rel = Path::new(rel);
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) { return Err("Unknown backup".into()); }
        let path = root.join(rel).canonicalize().map_err(|_| "That backup is gone")?;
        let base = game.save_dir.join(LOCAL_BACKUPS).canonicalize().map_err(|_| "Unknown backup")?;
        if !path.starts_with(&base) || path.strip_prefix(&base).map_err(|_| "Unknown backup")?.components().count() != 2 {
            return Err("Unknown backup".into());
        }
        let file = path.parent().and_then(Path::file_name).and_then(|n| n.to_str()).ok_or("Unknown backup")?;
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        {
            let _guard = SYNC_LOCK.lock().await;
            apply_backup_limit(&lib);
            if lib.moving.load(std::sync::atomic::Ordering::SeqCst) { return Err("A storage folder is being moved. Try again when it is done.".into()); }
            put_imported(&root, &game.save_dir, file, &bytes, None)?;
        }
        if lib.saves_on_romm() {
            if let Some(rom) = synced_rom(&lib, &game_id).await? {
                let report = sync_games(&lib, vec![rom], HashMap::from([(file.to_string(), Keep::Device)])).await?;
                let _ = app.emit("saves-synced", &report);
                return Ok(report);
            }
        }
        return Ok(Report::default());
    }
    let path = backup_path(&root, &id)?;
    let bytes = std::fs::read(&path).map_err(|_| "That backup is gone".to_string())?;
    let mut parts = id.split('/');
    let rom_id: i64 = parts.next().and_then(|n| n.parse().ok()).ok_or("Unknown backup")?;
    let game_id = format!("romm:{rom_id}");
    let rom = lib.rom(&game_id).ok().or_else(|| lib.saved_roms().unwrap_or_default().into_iter().find(|r| r.id == rom_id)).ok_or("The game for this backup is no longer in the saved library")?;
    // The backup folder is named after the sanitised file name, which is what lands on disk.
    let file = parts.next().ok_or("Unknown backup")?.to_string();
    {
        let _guard = SYNC_LOCK.lock().await;
        apply_backup_limit(&lib);
        if lib.moving.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("A storage folder is being moved. Try again when it is done.".into());
        }
        let target = game_dir(&root, &rom).join(&file);
        if let Ok(current) = std::fs::read(&target) {
            if current != bytes {
                backup(&root, rom_id, &file, Origin::Device, &current)?;
            }
        }
        write_atomic(&target, &bytes)?;
    }
    if !lib.saves_on_romm() { return Ok(Report::default()); }
    // A restored save is the player's choice, so it wins over RomM's copy.
    let report = sync_games(&lib, vec![rom], HashMap::from([(file, Keep::Device)])).await?;
    let _ = app.emit("saves-synced", &report);
    Ok(report)
}

/// Largest save file Romora imports: far above any console save, small enough to read whole.
const IMPORT_LIMIT: u64 = 64 * 1024 * 1024;

/// How the way a game is played takes a save the player brings.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Takes {
    /// A folder of files (a port's own): the file goes in at the next start, raw or
    /// unpacked, under the name it came with.
    Folder,
    /// Folders beside other games' (PSP, 3DS, Wii): only a ZIP of them says where files go.
    GameFolders,
    /// Single files its emulator names itself: they keep the names they came with.
    Named,
    /// One file named after the game. The type its emulator reads, when known.
    File(Option<String>),
}

/// The name an imported save takes in the game's save folder: its own, or for an emulator the
/// game's. A type that isn't a save type Romora knows gets the one the emulator reads.
pub(crate) fn import_name(picked: &Path, rom: &Path, takes: &Takes) -> Result<String, String> {
    let name = picked.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).ok_or("Choose a save file")?;
    let name = crate::save_files::untagged(&name);
    let Takes::File(reads) = takes else { return Ok(sanitize(&name)) };
    let ext = picked.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let lower = ext.to_ascii_lowercase();
    let known = SAVE_FORMATS.contains(&lower.as_str()) || crate::launcher::is_save_extension(&lower);
    let stem = rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(sanitize(&match (known.then_some(ext).or_else(|| reads.clone()), stem.is_empty()) {
        (Some(ext), false) => format!("{stem}.{ext}"),
        _ => name,
    }))
}

/// The files an import puts in the save folder: the one picked, or for an emulator what is
/// inside a ZIP.
fn imported(picked: &Path, bytes: Vec<u8>, rom: &Path, takes: &Takes) -> Result<Vec<(String, Vec<u8>)>, String> {
    let zipped = crate::save_files::is_zip(picked);
    let inside = if zipped { crate::save_files::read_from(std::io::Cursor::new(&bytes))?.files } else { Vec::new() };
    if zipped && inside.is_empty() {
        return Err("That ZIP holds no saves".into());
    }
    if !zipped && *takes == Takes::GameFolders {
        return Err("This emulator keeps a game's saves in folders. Import a ZIP of the game's save folder.".into());
    }
    if !zipped || *takes != Takes::Named && !matches!(takes, Takes::File(_)) {
        return Ok(vec![(import_name(picked, rom, takes)?, bytes)]);
    }
    // Notes and pictures beside the save in the ZIP are left out when a save type is there.
    let is_save = |name: &str| {
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        SAVE_FORMATS.contains(&ext.as_str()) || crate::launcher::is_save_extension(&ext)
    };
    let any = inside.iter().any(|(name, _)| is_save(name));
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    for (name, bytes) in inside.into_iter().filter(|(name, _)| !any || is_save(name)) {
        let name = import_name(Path::new(&name), rom, takes)?;
        if out.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
            return Err("That ZIP holds several saves. Unpack it and import the one you want.".into());
        }
        out.push((name, bytes));
    }
    Ok(out)
}

/// A save that reached the folder under another name (uploaded to RomM by hand) becomes the
/// game's own when an emulator that reads one file has none yet. Returns whether it did.
pub(crate) fn name_for_emulator(dir: &Path, rom: &Path, reads: &str) -> Result<bool, String> {
    let stem = rom.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let files = crate::save_files::others(dir);
    let is_games = |p: &Path| p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == stem) && !crate::save_files::is_zip(p);
    // Several can't be told apart: the player imports the one they want.
    let [only] = files.as_slice() else { return Ok(false) };
    if stem.is_empty() || is_games(only) {
        return Ok(false);
    }
    let bytes = std::fs::read(only).map_err(|e| format!("Could not read {}: {e}", only.display()))?;
    for (name, bytes) in imported(only, bytes, rom, &Takes::File(Some(reads.into())))? {
        write_atomic(&dir.join(name), &bytes)?;
    }
    Ok(true)
}

/// Puts `bytes` in `dir` as `name`, keeping what was there: in the backups when the game is on
/// RomM, else beside it as `<name>.<time>.bak` (never synced or read by an emulator).
fn put_imported(saves_root: &Path, dir: &Path, name: &str, bytes: &[u8], rom_id: Option<i64>) -> Result<(), String> {
    let target = dir.join(name);
    if let Ok(current) = std::fs::read(&target) {
        if current == bytes {
            return Ok(());
        }
        match rom_id {
            Some(id) => backup(saves_root, id, name, Origin::Device, &current)?,
            None => back_up_beside(dir, name, &current)?,
        }
    }
    write_atomic(&target, bytes)?;
    // The import is the newest save, so "keep newest" keeps it everywhere.
    let _ = std::fs::File::options().write(true).open(&target).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    Ok(())
}

/// Which of the save folder's files the next start uses, for the way the game is played.
pub(crate) fn in_use(dir: &Path, names: &[String], rom: &Path, takes: &Takes, archive: Option<&str>) -> BTreeSet<String> {
    if let Some(archive) = archive {
        let pending = crate::save_files::pending(&dir.join(archive), *takes != Takes::GameFolders).unwrap_or_default();
        let last = pending.last().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned());
        return last.into_iter().chain(pending.is_empty().then(|| archive.to_string())).filter(|n| names.contains(n)).collect();
    }
    if *takes == Takes::Named {
        return names.iter().filter(|n| !crate::save_files::is_zip(Path::new(n))).cloned().collect();
    }
    let stem = rom.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut slots = BTreeSet::new();
    let named: BTreeSet<String> = names
        .iter()
        .filter(|n| Path::new(n).file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == stem) && !crate::save_files::is_zip(Path::new(n)))
        // The newest of one save in several formats; `names` come newest first.
        .filter(|n| save_slot(n).is_none_or(|slot| slots.insert(slot)))
        .cloned()
        .collect();
    // A single file under another name is taken for the game's at the next start.
    if named.is_empty() && names.len() == 1 { names.iter().cloned().collect() } else { named }
}

/// Makes a file already in the save folder the save the next start uses. Returns the names
/// that now hold it.
fn use_local(saves_root: &Path, dir: &Path, name: &str, rom: &Path, takes: &Takes, archive: Option<&str>, rom_id: Option<i64>) -> Result<Vec<String>, String> {
    let path = dir.join(name);
    if let Some(archive) = archive {
        if name == archive {
            crate::save_files::took(dir)?;
        } else if name.ends_with(crate::save_files::ARCHIVE) {
            return Err("That save belongs to another way to play this game.".into());
        } else if *takes == Takes::GameFolders && !crate::save_files::is_zip(&path) {
            return Err("This emulator keeps a game's saves in folders. Import a ZIP of the game's save folder.".into());
        } else {
            crate::save_files::choose(dir, name)?;
        }
        return Ok(vec![name.to_string()]);
    }
    if name.ends_with(crate::save_files::ARCHIVE) {
        return Err("That save belongs to another way to play this game.".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not read {name}: {e}"))?;
    let files = imported(&path, bytes, rom, takes)?;
    for (file, bytes) in &files {
        put_imported(saves_root, dir, file, bytes, rom_id)?;
        let _ = std::fs::File::options().write(true).open(dir.join(file)).and_then(|f| f.set_modified(std::time::SystemTime::now()));
        // The same save in other formats goes to the backups: one save per game.
        let slot = save_slot(file);
        for (other, path) in local_files(dir) {
            if other != *file && slot.is_some() && save_slot(&other) == slot && !crate::save_formats::kept(dir).contains(&other) {
                let old = std::fs::read(&path).map_err(|e| format!("Could not read {other}: {e}"))?;
                match rom_id {
                    Some(id) => backup(saves_root, id, &other, Origin::Device, &old)?,
                    None => back_up_beside(dir, &other, &old)?,
                }
                std::fs::remove_file(&path).map_err(|e| format!("Could not move {other} to backups: {e}"))?;
            }
        }
    }
    Ok(files.into_iter().map(|(name, _)| name).collect())
}

/// Imports a save file the player picked (from another device, emulator or backup) as the
/// game's current save. What was there goes to the backups first; then RomM gets it.
#[tauri::command]
pub async fn import_save(app: AppHandle, lib: State<'_, Library>, id: String, path: String) -> Result<Report, String> {
    let picked = PathBuf::from(&path);
    let meta = std::fs::metadata(&picked).map_err(|e| format!("Could not open {path}: {e}"))?;
    if !meta.is_file() {
        return Err("Choose a save file, not a folder".into());
    }
    if meta.len() > IMPORT_LIMIT {
        return Err("That file is too big to be a save".into());
    }
    let bytes = std::fs::read(&picked).map_err(|e| format!("Could not read {path}: {e}"))?;
    let game = lib.game_file(&id).await?;
    let takes = crate::launcher::takes_saves(&app, &game).await;
    let files = imported(&picked, bytes, &game.path, &takes)?;
    let rom = if lib.saves_on_romm() { synced_rom(&lib, &id).await.ok().flatten() } else { None };
    {
        let _guard = SYNC_LOCK.lock().await;
        apply_backup_limit(&lib);
        if lib.moving.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("A storage folder is being moved. Try again when it is done.".into());
        }
        for (name, bytes) in &files {
            put_imported(&lib.folder(Place::Saves), &game.save_dir, name, bytes, rom.as_ref().map(|r| r.id))?;
            crate::save_files::choose(&game.save_dir, name)?;
        }
    }
    let Some(rom) = rom else { return Ok(Report::default()) };
    // The imported save is the player's choice, so it wins over RomM's copy.
    let report = sync_games(&lib, vec![rom], files.into_iter().map(|(name, _)| (name, Keep::Device)).collect()).await?;
    let _ = app.emit("saves-synced", &report);
    Ok(report)
}

/// The folder for a game's saves on this device.
#[tauri::command]
pub async fn game_save_dir(lib: State<'_, Library>, id: String) -> Result<String, String> {
    Ok(save_dir(&lib, &id).await?.to_string_lossy().into_owned())
}

#[derive(Serialize)]
pub struct SyncSettings {
    backups_per_file: usize,
    save_conversion: crate::save_formats::SaveChoice,
}

#[tauri::command]
pub fn sync_settings(lib: State<'_, Library>) -> SyncSettings {
    let s = lib.settings();
    SyncSettings { backups_per_file: s.backups_kept(), save_conversion: s.save_conversion }
}

/// How many backups each save file keeps on this device. Lowering it deletes the oldest
/// backups beyond it right away (on this device only; RomM keeps its copies).
#[tauri::command]
pub async fn set_backups_per_save(lib: State<'_, Library>, count: usize) -> Result<(), String> {
    if !crate::settings::BACKUPS_RANGE.contains(&count) {
        return Err("Keep 1 to 50 backups per save".into());
    }
    lib.update_config(|c| c.settings.backups_per_save = count)?;
    let _guard = SYNC_LOCK.lock().await;
    apply_backup_limit(&lib);
    prune_all_backups(&lib.folder(Place::Saves), count);
    Ok(())
}

/// What to do when a save has to be converted for another emulator (`ask` asks each time).
#[tauri::command]
pub fn set_save_conversion(lib: State<'_, Library>, choice: crate::save_formats::SaveChoice) -> Result<(), String> {
    lib.update_config(|c| c.settings.save_conversion = choice)
}

/// Keeps only the newest `keep` backups of every save file.
fn prune_all_backups(saves_root: &Path, keep: usize) {
    each_backup_folder(saves_root, &mut |dir| prune_backups(dir, keep));
}

/// Calls `f` with every save file's backups folder: synced games' (in `.romora/backups`) and
/// those of saves that stay on this device (each game's `.romora-backups`).
fn each_backup_folder(saves_root: &Path, f: &mut dyn FnMut(&Path)) {
    fn local(dir: &Path, f: &mut dyn FnMut(&Path)) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) { continue; }
            if entry.file_name() == LOCAL_BACKUPS {
                let Ok(files) = std::fs::read_dir(entry.path()) else { continue };
                for file in files.flatten().filter(|e| e.path().is_dir()) { f(&file.path()); }
            } else if entry.file_name() != META_DIR {
                local(&entry.path(), f);
            }
        }
    }
    local(saves_root, f);
    let Ok(games) = std::fs::read_dir(meta_dir(saves_root).join("backups")) else { return };
    for game in games.flatten().filter(|e| e.path().is_dir()) {
        let Ok(files) = std::fs::read_dir(game.path()) else { continue };
        for file in files.flatten().filter(|e| e.path().is_dir()) { f(&file.path()); }
    }
}

/// How many save backups this device keeps, and their size.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BackupTotal {
    pub files: usize,
    pub bytes: u64,
}

/// Counts every save backup on this device; with `delete`, deletes them too and counts what
/// went. Saves themselves are never touched, and RomM keeps its copies.
fn clear_backups(saves_root: &Path, delete: bool) -> BackupTotal {
    let mut total = BackupTotal::default();
    each_backup_folder(saves_root, &mut |dir| {
        for (_, _, path) in backup_files(dir) {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if delete && std::fs::remove_file(&path).is_err() { continue; }
            total.files += 1;
            total.bytes += size;
        }
        if delete { let _ = std::fs::remove_dir(dir); }
    });
    total
}

/// Settings › Saves: how many backups there are, or (`delete`) deletes them all from this
/// device and says how many went.
#[tauri::command]
pub async fn clear_save_backups(app: AppHandle, lib: State<'_, Library>, delete: bool) -> Result<BackupTotal, String> {
    let _guard = SYNC_LOCK.lock().await;
    if delete && lib.moving.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("A storage folder is being moved. Try again when it is done.".into());
    }
    let root = lib.folder(Place::Saves);
    let total = tauri::async_runtime::spawn_blocking(move || clear_backups(&root, delete)).await.map_err(|e| e.to_string())?;
    if delete {
        // Game infos list backups: they reload on this.
        let _ = app.emit("saves-synced", &Report::default());
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_backups_deletes_every_backup_and_no_save() {
        let root = std::env::temp_dir().join(format!("romora-clear-backups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("gba").join("Zelda");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Zelda.sav"), b"v1").unwrap();
        back_up_beside(&game, "Zelda.sav", b"v0").unwrap();
        backup_into(&backup_dir(&root, 7, "Zelda.srm"), Origin::Romm, b"remote", 3).unwrap();
        let counted = clear_backups(&root, false);
        assert_eq!(counted, BackupTotal { files: 2, bytes: 8 });
        assert_eq!(clear_backups(&root, true), counted);
        assert_eq!(clear_backups(&root, false), BackupTotal::default());
        assert_eq!(std::fs::read(game.join("Zelda.sav")).unwrap(), b"v1");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn local_saves_keep_a_backup_of_what_a_newer_save_replaced() {
        let dir = std::env::temp_dir().join(format!("romora-local-copies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("card.zip"), b"old").unwrap();
        std::fs::write(dir.join("same.sav"), b"same").unwrap();
        let before = LocalCopies::take(&dir);
        std::fs::write(dir.join("card.zip"), b"new").unwrap();
        assert_eq!(before.back_up_replaced().unwrap(), 1);
        let kept = backup_files(&dir.join(LOCAL_BACKUPS).join("card.zip"));
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(&kept[0].2).unwrap(), b"old");
        // Only the newest backups stay, and backups are never read as saves.
        for n in 0..(BACKUPS_PER_FILE + 2) {
            let before = LocalCopies::take(&dir);
            std::fs::write(dir.join("card.zip"), format!("v{n}")).unwrap();
            before.back_up_replaced().unwrap();
        }
        assert_eq!(backup_files(&dir.join(LOCAL_BACKUPS).join("card.zip")).len(), BACKUPS_PER_FILE);
        assert_eq!(local_files(&dir).keys().collect::<Vec<_>>(), ["card.zip", "same.sav"]);
        std::fs::remove_dir_all(dir).ok();
    }
    use crate::locks::MutexExt;
    use std::sync::Mutex;

    /// An in-memory RomM.
    #[derive(Default)]
    struct Fake {
        saves: Mutex<Vec<(RemoteSave, Vec<u8>)>>,
        fetches: Mutex<usize>,
        clock: Mutex<i64>,
        /// A file whose channel is still empty.
        empty_channel: Mutex<Option<String>>,
        /// Files another one took the place of.
        replaced: Mutex<BTreeSet<String>>,
    }

    impl Fake {
        fn put(&self, rom_id: i64, file: &str, bytes: &[u8]) -> RemoteSave {
            let mut clock = self.clock.locked();
            *clock += 1;
            let updated_at = format!("2026-12-03T10:00:{:02}Z", *clock);
            let mut saves = self.saves.locked();
            saves.retain(|(s, _)| !(s.rom_id == rom_id && s.file_name == file));
            let save = RemoteSave {
                id: *clock,
                rom_id,
                file_name: file.into(),
                emulator: None,
                file_size_bytes: bytes.len() as u64,
                updated_at,
                download_path: None,
                missing_from_fs: false,
            };
            saves.push((save.clone(), bytes.to_vec()));
            save
        }
        fn get(&self, file: &str) -> Option<Vec<u8>> {
            self.saves.locked().iter().find(|(s, _)| s.file_name == file).map(|(_, b)| b.clone())
        }
    }

    impl Remote for Fake {
        async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String> {
            Ok(self.saves.locked().iter().filter(|(s, _)| s.rom_id == rom_id).map(|(s, _)| s.clone()).collect())
        }
        async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String> {
            *self.fetches.locked() += 1;
            self.saves.locked().iter().find(|(s, _)| s.id == save.id).map(|(_, b)| b.clone()).ok_or("gone".into())
        }
        async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String> {
            *self.empty_channel.locked() = None;
            Ok(self.put(rom_id, file, &bytes))
        }
        fn can_be_gone(&self, _: i64, file: &str) -> bool {
            !self.replaced.locked().contains(file)
        }
        fn wants(&self, _: i64, file: &str) -> bool {
            self.empty_channel.locked().as_deref() == Some(file)
        }
    }

    fn rom() -> Rom {
        Rom {
            id: 7,
            name: Some("Zelda".into()),
            fs_name: "Zelda (USA).z64".into(),
            platform_slug: "n64".into(),
            platform_display_name: None,
            fs_size_bytes: 0,
            path_cover_small: None,
            path_cover_large: None,
            has_multiple_files: false,
            sha1_hash: None,
            ra_id: None,
            igdb_id: None,
            rom_user: None,
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-saves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tauri::async_runtime::block_on(f)
    }

    fn sync(fake: &Fake, root: &Path) -> Report {
        block(sync_rom(fake, root, &rom(), &HashMap::new())).unwrap()
    }

    fn answer(fake: &Fake, root: &Path, file: &str, keep: Keep) -> Report {
        block(sync_rom(fake, root, &rom(), &HashMap::from([(file.to_string(), keep)]))).unwrap()
    }

    fn set_mtime(path: &Path, secs: i64) {
        let f = std::fs::File::options().write(true).open(path).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64)).unwrap();
    }

    #[test]
    fn an_empty_channel_gets_the_save_and_a_replaced_file_is_not_asked_about() {
        let root = tmp("channel");
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.zip", "raw.gci"] { std::fs::write(dir.join(name), name).unwrap(); }
        let fake = Fake::default();
        assert_eq!(sync(&fake, &root).uploaded.len(), 2);
        *fake.empty_channel.locked() = Some("a.zip".into());
        assert_eq!(sync(&fake, &root).uploaded, ["Zelda: a.zip"], "the same save, but not in its channel");
        assert!(list_backup_entries(&root, &[rom()]).is_empty(), "nothing was replaced");
        assert!(sync(&fake, &root).uploaded.is_empty());
        fake.saves.locked().retain(|(s, _)| s.file_name != "raw.gci");
        assert_eq!(sync(&fake, &root).gone_from_romm.len(), 1);
        fake.replaced.locked().insert("raw.gci".into());
        let r = sync(&fake, &root);
        assert!(r.gone_from_romm.is_empty() && r.uploaded.is_empty());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn imported_emulator_saves_take_the_game_file_name() {
        let rom = Path::new("/roms/gba/Pokemon Emerald (USA).gba");
        let name = |picked: &str, takes: &Takes| import_name(Path::new(picked), rom, takes).unwrap();
        let file = Takes::File(Some("sav".into()));
        assert_eq!(name("/x/old name.sav", &file), "Pokemon Emerald (USA).sav");
        assert_eq!(name("/x/backup.SRM", &file), "Pokemon Emerald (USA).SRM");
        assert_eq!(name("/x/any.xyz", &file), "Pokemon Emerald (USA).sav");
        assert_eq!(name("/x/any.xyz", &Takes::File(None)), "any.xyz");
        // A port finds its files by their own names.
        assert_eq!(name("/x/zelda.gci", &Takes::Folder), "zelda.gci");
        assert_eq!(name("/x/slot1.sav", &Takes::Folder), "slot1.sav");
        assert!(import_name(Path::new("/x/.hidden"), rom, &file).is_err());
    }

    #[test]
    fn a_zipped_save_is_unpacked_for_an_emulator() {
        let rom = Path::new("/roms/gba/Game.gba");
        let file = Takes::File(Some("sav".into()));
        let zip = crate::save_files::wrap(&[("backup/old.sav", b"save"), ("backup/readme.txt", b"hi")]);
        let names = |r: Result<Vec<(String, Vec<u8>)>, String>| r.map(|f| f.into_iter().map(|(n, _)| n).collect::<Vec<_>>());
        assert_eq!(names(imported(Path::new("/x/a.zip"), zip.clone(), rom, &file)).unwrap(), ["Game.sav"]);
        assert_eq!(names(imported(Path::new("/x/a.zip"), zip.clone(), rom, &Takes::Folder)).unwrap(), ["a.zip"]);
        let two = crate::save_files::wrap(&[("a.sav", b"1"), ("b.sav", b"2")]);
        assert_eq!(names(imported(Path::new("/x/a.zip"), zip.clone(), rom, &Takes::Named)).unwrap(), ["old.sav"]);
        assert!(imported(Path::new("/x/DATA.BIN"), b"x".to_vec(), rom, &Takes::GameFolders).is_err());
        assert!(imported(Path::new("/x/a.zip"), two, rom, &file).is_err());
        assert!(imported(Path::new("/x/a.zip"), b"not a zip".to_vec(), rom, &file).is_err());

        // The same when it came through RomM under another name.
        let dir = tmp("named");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("upload.zip"), &zip).unwrap();
        assert!(name_for_emulator(&dir, rom, "sav").unwrap());
        assert_eq!(std::fs::read(dir.join("Game.sav")).unwrap(), b"save");
        assert!(!name_for_emulator(&dir, rom, "sav").unwrap(), "the game has its save now");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_save_in_use_is_marked_and_can_be_changed() {
        let dir = tmp("in-use");
        std::fs::create_dir_all(&dir).unwrap();
        let rom = Path::new("/roms/ngc/Zelda.iso");
        let (card, raw) = ("dusklight-card-a.romora-saves.zip", "01-GZ2E-gczelda2 [2026-12-15_22-16-30-182].gci");
        std::fs::write(dir.join(card), b"zip").unwrap();
        std::fs::write(dir.join(raw), b"raw").unwrap();
        let used = |names: &[&str], takes: &Takes, archive| {
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            in_use(&dir, &names, rom, takes, archive).into_iter().collect::<Vec<_>>()
        };
        let pick = |name: &str, takes: &Takes, archive| use_local(&dir, &dir, name, rom, takes, archive, None);
        // A port: exactly one, and picking changes it both ways.
        let port = || used(&[raw, card], &Takes::Folder, Some(card));
        assert_eq!(port(), [card]);
        pick(raw, &Takes::Folder, Some(card)).unwrap();
        assert_eq!(port(), [raw]);
        pick(card, &Takes::Folder, Some(card)).unwrap();
        assert_eq!(port(), [card]);
        assert!(pick(card, &Takes::Folder, Some("other.romora-saves.zip")).is_err());

        // An emulator: the newest format of the game's own save.
        let file = Takes::File(Some("sav".into()));
        assert_eq!(used(&["old.sav", "Zelda.srm", "Zelda.sav"], &file, None), ["Zelda.srm"]);
        assert_eq!(used(&["old.sav"], &file, None), ["old.sav"]);
        std::fs::write(dir.join("Zelda.srm"), b"srm").unwrap();
        std::fs::write(dir.join("old.sav"), b"old").unwrap();
        assert_eq!(pick("old.sav", &file, None).unwrap(), ["Zelda.sav"]);
        assert_eq!(std::fs::read(dir.join("Zelda.sav")).unwrap(), b"old");
        assert!(!dir.join("Zelda.srm").exists() && dir.join(LOCAL_BACKUPS).join("Zelda.srm").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn importing_keeps_the_save_it_replaces() {
        let root = tmp("import");
        let dir = root.join("gba/Game");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Game.sav"), b"old").unwrap();
        // On RomM: the old save goes to the backups.
        put_imported(&root, &dir, "Game.sav", b"new", Some(7)).unwrap();
        assert_eq!(std::fs::read(dir.join("Game.sav")).unwrap(), b"new");
        let kept = backup_files(&backup_dir(&root, 7, "Game.sav"));
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(&kept[0].2).unwrap(), b"old");
        // The same file again changes nothing.
        put_imported(&root, &dir, "Game.sav", b"new", Some(7)).unwrap();
        assert_eq!(backup_files(&backup_dir(&root, 7, "Game.sav")).len(), 1);
        // Not on RomM: the old save stays beside it, where sync and emulators ignore it.
        put_imported(&root, &dir, "Game.sav", b"newer", None).unwrap();
        let beside = backup_files(&dir.join(LOCAL_BACKUPS).join("Game.sav"));
        assert_eq!(beside.len(), 1);
        assert_eq!(std::fs::read(&beside[0].2).unwrap(), b"new");
        assert_eq!(local_files(&dir).keys().collect::<Vec<_>>(), ["Game.sav"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn local_checkpoints_keep_changed_saves_without_a_server() {
        let root = tmp("local-checkpoints");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Game.sav"), b"first").unwrap();
        checkpoint_local(&root).unwrap();
        checkpoint_local(&root).unwrap();
        let backups = root.join(LOCAL_BACKUPS).join("Game.sav");
        assert_eq!(backup_files(&backups).len(), 1);
        std::fs::write(root.join("Game.sav"), b"second").unwrap();
        checkpoint_local(&root).unwrap();
        let kept = backup_files(&backups);
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().any(|(_, _, p)| std::fs::read(p).unwrap() == b"first"));
        assert_eq!(local_files(&root).len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn game_folder_uses_platform_and_rom_name() {
        assert_eq!(game_dir(Path::new("/s"), &rom()), Path::new("/s/n64/Zelda (USA)"));
    }

    #[test]
    fn uploads_new_local_save_then_downloads_remote_change() {
        let root = tmp("roundtrip");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Zelda.srm"), b"v1").unwrap();

        let r = sync(&fake, &root);
        assert_eq!(r.uploaded.len(), 1);
        assert_eq!(fake.get("Zelda.srm").unwrap(), b"v1");

        // Nothing changed: no transfer and no download to compare.
        let before = *fake.fetches.locked();
        let r = sync(&fake, &root);
        assert!(r.uploaded.is_empty() && r.downloaded.is_empty());
        assert_eq!(*fake.fetches.locked(), before);

        // Another device uploads: this one downloads it and keeps a backup of v1.
        fake.put(7, "Zelda.srm", b"v2");
        let r = sync(&fake, &root);
        assert_eq!(r.downloaded.len(), 1);
        assert_eq!(std::fs::read(dir.join("Zelda.srm")).unwrap(), b"v2");
        let backups = list_backup_entries(&root, &[rom()]);
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].origin, Origin::Device);
        assert_eq!(std::fs::read(backup_path(&root, &backups[0].id).unwrap()).unwrap(), b"v1");
        std::fs::remove_dir_all(root).ok();
    }

    /// Remembers what a sync told Downloads.
    #[derive(Default)]
    struct Seen(Mutex<Vec<String>>);

    impl Transfers for Seen {
        fn started(&self, game_id: &str, _: &str, file: &str, upload: bool, _: u64) {
            self.0.locked().push(format!("{} {game_id}/{file}", if upload { "up" } else { "down" }));
        }
        fn finished(&self, game_id: &str, file: &str, result: &Result<(), String>) {
            self.0.locked().push(format!("{} {game_id}/{file}", if result.is_ok() { "done" } else { "failed" }));
        }
    }

    #[test]
    fn each_transfer_shows_in_downloads() {
        let root = tmp("transfers");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Zelda.srm"), b"v1").unwrap();
        let seen = Seen::default();
        block(sync_rom_reporting(&fake, &root, &rom(), &HashMap::new(), &seen)).unwrap();
        fake.put(7, "Zelda.srm", b"v2");
        block(sync_rom_reporting(&fake, &root, &rom(), &HashMap::new(), &seen)).unwrap();
        assert_eq!(*seen.0.locked(), ["up romm:7/Zelda.srm", "done romm:7/Zelda.srm", "down romm:7/Zelda.srm", "done romm:7/Zelda.srm"]);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn downloads_saves_missing_on_device() {
        let root = tmp("fresh");
        let fake = Fake::default();
        fake.put(7, "Zelda.srm", b"cloud");
        fake.put(8, "Other.srm", b"not this game");
        let r = sync(&fake, &root);
        assert_eq!(r.downloaded, vec!["Zelda: Zelda.srm"]);
        assert_eq!(std::fs::read(game_dir(&root, &rom()).join("Zelda.srm")).unwrap(), b"cloud");
        assert!(!game_dir(&root, &rom()).join("Other.srm").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn conflict_waits_for_the_player_and_backs_up_the_other() {
        let root = tmp("conflict");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Zelda.srm");
        std::fs::write(&file, b"base").unwrap();
        sync(&fake, &root);

        // Both sides change: nothing moves until the player answers, even if one is newer.
        fake.put(7, "Zelda.srm", b"remote edit");
        std::fs::write(&file, b"local edit").unwrap();
        set_mtime(&file, romm::parse_time("2026-12-04T00:00:00Z").unwrap());
        let r = sync(&fake, &root);
        assert_eq!(r.conflicts.len(), 1);
        assert!(r.uploaded.is_empty() && r.downloaded.is_empty());
        assert_eq!(std::fs::read(&file).unwrap(), b"local edit");
        assert_eq!(fake.get("Zelda.srm").unwrap(), b"remote edit");

        // Keep this device's: RomM's copy goes to the backups first.
        let r = answer(&fake, &root, "Zelda.srm", Keep::Device);
        assert_eq!(r.uploaded.len(), 1);
        assert_eq!(fake.get("Zelda.srm").unwrap(), b"local edit");
        let b = list_backup_entries(&root, &[rom()]);
        assert_eq!(b[0].origin, Origin::Romm);
        assert_eq!(std::fs::read(backup_path(&root, &b[0].id).unwrap()).unwrap(), b"remote edit");

        // Again, keeping RomM's: this device's copy goes to the backups first.
        fake.put(7, "Zelda.srm", b"remote again");
        std::fs::write(&file, b"old local").unwrap();
        assert_eq!(sync(&fake, &root).conflicts.len(), 1);
        let r = answer(&fake, &root, "Zelda.srm", Keep::Romm);
        assert_eq!(r.downloaded.len(), 1);
        assert_eq!(std::fs::read(&file).unwrap(), b"remote again");
        assert!(list_backup_entries(&root, &[rom()]).iter().any(|b| b.origin == Origin::Device));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_first_meeting_of_two_different_saves_is_asked() {
        let root = tmp("ask");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Zelda.srm"), b"mine").unwrap();
        fake.put(7, "Zelda.srm", b"theirs");
        let r = sync(&fake, &root);
        assert_eq!(r.conflicts.len(), 1);
        assert_eq!(std::fs::read(dir.join("Zelda.srm")).unwrap(), b"mine");
        assert_eq!(fake.get("Zelda.srm").unwrap(), b"theirs");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_save_gone_from_romm_is_asked_about_then_kept_here() {
        let root = tmp("gone");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Zelda.srm"), b"mine").unwrap();
        assert_eq!(sync(&fake, &root).uploaded.len(), 1);
        fake.saves.locked().clear();

        let r = sync(&fake, &root);
        assert_eq!(r.gone_from_romm.len(), 1);
        assert!(r.uploaded.is_empty());
        // Kept here: not uploaded, and not asked again, even after it changes.
        let r = answer(&fake, &root, "Zelda.srm", Keep::Here);
        assert!(r.uploaded.is_empty() && r.gone_from_romm.is_empty());
        std::fs::write(dir.join("Zelda.srm"), b"played more").unwrap();
        let r = sync(&fake, &root);
        assert!(r.uploaded.is_empty() && r.gone_from_romm.is_empty() && r.conflicts.is_empty(), "{r:?}");
        assert!(fake.get("Zelda.srm").is_none());

        // Upload it again instead.
        let r = answer(&fake, &root, "Zelda.srm", Keep::Device);
        assert!(r.uploaded.is_empty(), "kept here stays kept here: {r:?}");
        std::fs::remove_dir_all(root).ok();
    }

    /// RomM's time for the fake's saves, in Unix seconds (2026-12-03T10:00:00Z).
    const FAKE_EPOCH: i64 = 1_796_292_000;

    #[test]
    fn tells_save_formats_of_one_game_apart() {
        assert_eq!(save_slot("Wario Land 4 (USA, Europe).SaveRAM").as_deref(), Some("wario land 4 (usa, europe)"));
        assert_eq!(save_slot("Wario Land 4 (USA, Europe).sav").as_deref(), Some("wario land 4 (usa, europe)"));
        assert_eq!(save_slot("Pokemon.rtc"), None, "clock files go with the save, not instead of it");
        assert_eq!(save_slot("Mario.eep"), None);
        assert_eq!(save_slot(".sav"), None);
    }

    #[test]
    fn keeps_one_save_per_game_and_backs_up_the_older_format() {
        let root = tmp("one-save");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        // Two emulators wrote their own copy; both reached RomM.
        fake.put(7, "Zelda.sav", b"mgba");
        fake.put(7, "Zelda.SaveRAM", b"bizhawk");
        std::fs::write(dir.join("Zelda.sav"), b"mgba-played").unwrap();
        set_mtime(&dir.join("Zelda.sav"), FAKE_EPOCH + 600);
        std::fs::write(dir.join("Zelda.SaveRAM"), b"bizhawk").unwrap();
        set_mtime(&dir.join("Zelda.SaveRAM"), FAKE_EPOCH - 600);

        let r = answer(&fake, &root, "Zelda.sav", Keep::Device);
        assert_eq!(r.superseded, ["Zelda: Zelda.SaveRAM"]);
        assert_eq!(r.uploaded, ["Zelda: Zelda.sav"]);
        assert!(!dir.join("Zelda.SaveRAM").exists());
        // Nothing is lost: the older copy is in the backups, and RomM's copy is left alone.
        let backups = list_backup_entries(&root, &[rom()]);
        let older = backups.iter().find(|b| b.file_name == "Zelda.SaveRAM").expect("older format backed up");
        assert_eq!(older.origin, Origin::Device);
        assert_eq!(std::fs::read(backup_path(&root, &older.id).unwrap()).unwrap(), b"bizhawk");
        assert_eq!(fake.get("Zelda.SaveRAM").unwrap(), b"bizhawk");

        // The next sync has nothing more to do.
        let r = sync(&fake, &root);
        assert!(r.superseded.is_empty() && r.uploaded.is_empty() && r.downloaded.is_empty());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_new_device_downloads_only_the_newest_format() {
        let root = tmp("one-save-fresh");
        let fake = Fake::default();
        fake.put(7, "Zelda.sav", b"old");
        fake.put(7, "Zelda.SaveRAM", b"new");
        let r = sync(&fake, &root);
        assert_eq!(r.downloaded, ["Zelda: Zelda.SaveRAM"]);
        let dir = game_dir(&root, &rom());
        assert!(dir.join("Zelda.SaveRAM").is_file());
        assert!(!dir.join("Zelda.sav").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn the_player_can_switch_to_another_copy() {
        let root = tmp("use-copy");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        fake.put(7, "Zelda.sav", b"mgba");
        fake.put(7, "Zelda.SaveRAM", b"bizhawk");
        // Synced: BizHawk's newer copy is in use.
        sync(&fake, &root);
        assert!(dir.join("Zelda.SaveRAM").is_file() && !dir.join("Zelda.sav").exists());

        let aside = block(use_copy(&fake, &root, &rom(), "Zelda.sav")).unwrap();
        assert_eq!(aside, ["Zelda.SaveRAM"]);
        let r = sync(&fake, &root);
        assert!(r.superseded.is_empty() && r.downloaded.is_empty(), "the pick stays: {r:?}");
        assert_eq!(std::fs::read(dir.join("Zelda.sav")).unwrap(), b"mgba");
        assert!(!dir.join("Zelda.SaveRAM").exists());
        assert!(list_backup_entries(&root, &[rom()]).iter().any(|b| b.file_name == "Zelda.SaveRAM"));
        // Both stay on RomM; the chosen one is the newest there now.
        assert_eq!(fake.get("Zelda.SaveRAM").unwrap(), b"bizhawk");
        let newest = fake.saves.locked().iter().max_by_key(|(s, _)| s.updated_at.clone()).map(|(s, _)| s.file_name.clone());
        assert_eq!(newest.as_deref(), Some("Zelda.sav"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn each_save_file_keeps_its_own_backups_and_lowering_the_limit_prunes() {
        let root = tmp("prune-all");
        for i in 0..(BACKUPS_PER_FILE + 1) {
            backup(&root, 7, "Zelda.sav", Origin::Device, format!("s{i}").as_bytes()).unwrap();
            backup(&root, 7, "Zelda.SaveRAM", Origin::Device, format!("b{i}").as_bytes()).unwrap();
        }
        let count = |f: &str| list_backup_entries(&root, &[rom()]).iter().filter(|b| b.file_name == f).count();
        assert_eq!((count("Zelda.sav"), count("Zelda.SaveRAM")), (BACKUPS_PER_FILE, BACKUPS_PER_FILE));
        prune_all_backups(&root, 2);
        assert_eq!((count("Zelda.sav"), count("Zelda.SaveRAM")), (2, 2));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn keeps_only_the_newest_backups() {
        let root = tmp("prune");
        for i in 0..(BACKUPS_PER_FILE + 3) {
            backup(&root, 7, "Zelda.srm", Origin::Device, format!("{i}").as_bytes()).unwrap();
        }
        let list = list_backup_entries(&root, &[rom()]);
        assert_eq!(list.len(), BACKUPS_PER_FILE);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn backup_ids_cannot_escape() {
        let root = Path::new("/s");
        assert!(backup_path(root, "7/Zelda.srm/123-device").is_ok());
        assert!(backup_path(root, "../../etc/passwd").is_err());
        assert!(backup_path(root, "7/../x").is_err());
        assert!(backup_path(root, "/etc/passwd/x").is_err());
    }

    #[test]
    fn newest_remote_wins_per_name() {
        let mk = |id, t: &str| RemoteSave {
            id,
            rom_id: 7,
            file_name: "a.srm".into(),
            emulator: None,
            file_size_bytes: 0,
            updated_at: t.into(),
            download_path: None,
            missing_from_fs: false,
        };
        let m = newest_by_name(vec![mk(1, "2026-01-02T00:00:00Z"), mk(2, "2026-01-03T00:00:00Z"), mk(3, "2026-01-01T00:00:00Z")]);
        assert_eq!(m["a.srm"].id, 2);
        let odd = newest_by_name(vec![RemoteSave { file_name: "a:b.srm".into(), ..mk(4, "2026-01-01T00:00:00Z") }]);
        assert!(odd.contains_key("a_b.srm"), "remote names pair with the sanitised local name");
    }
}
