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
use crate::settings::ConflictPolicy;
use crate::storage::Place;
use crate::sync::{decide, SaveState, SyncAction};

/// Backups kept per save file; older ones are removed.
pub const BACKUPS_PER_FILE: usize = 5;
const META_DIR: &str = ".romora";

/// One sync at a time, so a game closing during a manual sync can't race it.
static SYNC_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What both sides held after the last sync of one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub sha1: String,
    /// RomM's `updated_at` for that version, so an unchanged remote save needs no download.
    pub remote_updated_at: String,
}

type Records = BTreeMap<String, Record>;

fn record_key(rom_id: i64, file: &str) -> String {
    format!("{rom_id}/{file}")
}

fn meta_dir(saves_root: &Path) -> PathBuf {
    saves_root.join(META_DIR)
}

fn load_records(saves_root: &Path) -> Records {
    std::fs::read_to_string(meta_dir(saves_root).join("sync.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_records(saves_root: &Path, records: &Records) -> Result<(), String> {
    let dir = meta_dir(saves_root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(records).map_err(|e| e.to_string())?;
    write_atomic(&dir.join("sync.json"), text.as_bytes())
}

/// Writes next to the target then renames, so a crash never leaves half a save.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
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
fn local_files(dir: &Path) -> BTreeMap<String, PathBuf> {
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

/// Copies `bytes` into the backups and drops the oldest beyond [`BACKUPS_PER_FILE`].
fn backup(saves_root: &Path, rom_id: i64, file: &str, origin: Origin, bytes: &[u8]) -> Result<(), String> {
    let dir = backup_dir(saves_root, rom_id, file);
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
    prune_backups(&dir, BACKUPS_PER_FILE);
    Ok(())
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
    /// Both sides changed and the policy is to ask.
    pub conflicts: Vec<Conflict>,
    /// Games whose sync failed, with the reason.
    pub errors: Vec<String>,
}

impl Report {
    fn merge(&mut self, other: Report) {
        self.uploaded.extend(other.uploaded);
        self.downloaded.extend(other.downloaded);
        self.conflicts.extend(other.conflicts);
        self.errors.extend(other.errors);
    }
}

/// Talks to RomM for one sync. A trait so the sync can be tested without a server.
#[allow(async_fn_in_trait)]
pub trait Remote {
    async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String>;
    async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String>;
    async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String>;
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

/// Syncs every save file of one game. `overrides` forces a choice for files the player
/// already decided on (from an earlier conflict).
pub async fn sync_rom(
    remote: &impl Remote,
    saves_root: &Path,
    rom: &Rom,
    policy: ConflictPolicy,
    overrides: &HashMap<String, ConflictPolicy>,
) -> Result<Report, String> {
    let dir = game_dir(saves_root, rom);
    let game_id = format!("romm:{}", rom.id);
    let game = rom.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| rom.fs_name.clone());
    let local = local_files(&dir);
    let remote_saves = newest_by_name(remote.list(rom.id).await?);
    let mut records = load_records(saves_root);
    let mut report = Report::default();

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

        let file_policy = overrides.get(name.as_str()).copied().unwrap_or(policy);
        let last = record.as_ref().map(|r| r.sha1.as_str());
        match decide(local_state.as_ref(), remote_state.as_ref(), last, file_policy) {
            SyncAction::Nothing => {
                if let (Some(l), Some(r)) = (&local_state, r) {
                    records.insert(key, Record { sha1: l.sha1.clone(), remote_updated_at: r.updated_at.clone() });
                }
            }
            SyncAction::Upload => {
                let bytes = local_bytes.expect("upload has a local file");
                let sha1 = local_state.as_ref().map(|s| s.sha1.clone()).unwrap_or_default();
                if let Some(r) = r {
                    let old = match remote_bytes.take() {
                        Some(b) => b,
                        None => remote.fetch(r).await?,
                    };
                    backup(saves_root, rom.id, name, Origin::Romm, &old)?;
                }
                let stored = remote.store(rom.id, name, bytes).await?;
                records.insert(key, Record { sha1, remote_updated_at: stored.updated_at });
                report.uploaded.push(format!("{game}: {name}"));
            }
            SyncAction::Download => {
                let r = r.expect("download has a remote save");
                let bytes = match remote_bytes.take() {
                    Some(b) => b,
                    None => remote.fetch(r).await?,
                };
                if let Some(old) = &local_bytes {
                    backup(saves_root, rom.id, name, Origin::Device, old)?;
                }
                write_atomic(&dir.join(sanitize(name)), &bytes)?;
                records.insert(key, Record { sha1: sha1_hex(&bytes), remote_updated_at: r.updated_at.clone() });
                report.downloaded.push(format!("{game}: {name}"));
            }
            SyncAction::AskPlayer => report.conflicts.push(Conflict {
                game_id: game_id.clone(),
                game: game.clone(),
                file_name: name.clone(),
                device_modified: local_state.map(|s| s.modified).unwrap_or(0),
                romm_modified: remote_state.map(|s| s.modified).unwrap_or(0),
            }),
        }
        // Keep progress even if a later file fails.
        save_records(saves_root, &records)?;
    }
    Ok(report)
}

async fn sync_games(lib: &Library, roms: Vec<Rom>, overrides: HashMap<String, ConflictPolicy>) -> Result<Report, String> {
    let _guard = SYNC_LOCK.lock().await;
    if lib.moving.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("A storage folder is being moved. Saves will sync when it is done.".into());
    }
    let remote = Romm(lib.romm_auth().await?);
    let root = lib.folder(Place::Saves);
    let policy = lib.settings().conflict_policy;
    let mut report = Report::default();
    for rom in roms {
        match sync_rom(&remote, &root, &rom, policy, &overrides).await {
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
async fn synced_rom(lib: &Library, game_id: &str) -> Result<Option<Rom>, String> {
    if game_id.starts_with(crate::sources::romm::ID_PREFIX) {
        return rom_for(lib, game_id).await.map(Some);
    }
    match lib.source() {
        Some(crate::sources::Source::Folder(folder)) => {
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
    if !lib.saves_on_romm() {
        return Ok(Report::default());
    }
    let Some(rom) = synced_rom(&lib, game_id).await? else { return Ok(Report::default()) };
    let report = sync_games(&lib, vec![rom], HashMap::new()).await?;
    let _ = app.emit("saves-synced", &report);
    Ok(report)
}

/// The folder a game's emulator or recomp should write its saves to.
pub async fn save_dir(lib: &Library, game_id: &str) -> Result<PathBuf, String> {
    Ok(lib.game_file(game_id).await?.save_dir)
}

// ---------- Commands ----------

/// Syncs one game's saves now.
#[tauri::command]
pub async fn sync_game_saves(app: AppHandle, id: String) -> Result<Report, String> {
    sync_game(&app, &id).await
}

/// Syncs every game that has saves on this device or on RomM.
#[tauri::command]
pub async fn sync_all_saves(app: AppHandle, lib: State<'_, Library>) -> Result<Report, String> {
    if !lib.saves_on_romm() {
        return Ok(Report::default());
    }
    let mut roms = lib.roms().await?;
    // Games from a folder: only the RomM games that are in that folder.
    if let Some(crate::sources::Source::Folder(folder)) = lib.source() {
        let entries = tauri::async_runtime::spawn_blocking(move || folder.scan()).await.map_err(|e| e.to_string())?;
        let wanted: BTreeSet<i64> =
            entries.iter().filter_map(|e| crate::sources::folder::find_twin(e, &roms)).map(|r| r.id).collect();
        roms.retain(|r| wanted.contains(&r.id));
    }
    let auth = lib.romm_auth().await?;
    let with_remote: BTreeSet<i64> = romm::list_saves(&auth, None).await?.iter().map(|s| s.rom_id).collect();
    let root = lib.folder(Place::Saves);
    let picked: Vec<Rom> = roms
        .into_iter()
        .filter(|r| with_remote.contains(&r.id) || !local_files(&game_dir(&root, r)).is_empty())
        .collect();
    let report = sync_games(&lib, picked, HashMap::new()).await?;
    let _ = app.emit("saves-synced", &report);
    Ok(report)
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    Device,
    Romm,
}

/// Settles a conflict the player was asked about. The other side is backed up first.
#[tauri::command]
pub async fn resolve_save_conflict(
    app: AppHandle,
    lib: State<'_, Library>,
    id: String,
    file_name: String,
    keep: Keep,
) -> Result<Report, String> {
    let rom = rom_for(&lib, &id).await?;
    let policy = match keep {
        Keep::Device => ConflictPolicy::KeepLocal,
        Keep::Romm => ConflictPolicy::KeepRemote,
    };
    let report = sync_games(&lib, vec![rom], HashMap::from([(file_name, policy)])).await?;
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
pub async fn list_save_backups(lib: State<'_, Library>) -> Result<Vec<BackupEntry>, String> {
    let roms = if lib.saves_on_romm() { lib.roms().await.unwrap_or_default() } else { Vec::new() };
    let root = lib.folder(Place::Saves);
    tauri::async_runtime::spawn_blocking(move || list_backup_entries(&root, &roms))
        .await
        .map_err(|e| e.to_string())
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
pub async fn restore_save_backup(app: AppHandle, lib: State<'_, Library>, id: String) -> Result<Report, String> {
    let root = lib.folder(Place::Saves);
    let path = backup_path(&root, &id)?;
    let bytes = std::fs::read(&path).map_err(|_| "That backup is gone".to_string())?;
    let mut parts = id.split('/');
    let rom_id: i64 = parts.next().and_then(|n| n.parse().ok()).ok_or("Unknown backup")?;
    let game_id = format!("romm:{rom_id}");
    let rom = rom_for(&lib, &game_id).await?;
    // The backup folder is named after the sanitised file name, which is what lands on disk.
    let file = parts.next().ok_or("Unknown backup")?.to_string();
    {
        let _guard = SYNC_LOCK.lock().await;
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
    // A restored save is the player's choice, so it wins over RomM's copy.
    let report = sync_games(&lib, vec![rom], HashMap::from([(file, ConflictPolicy::KeepLocal)])).await?;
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
    conflict_policy: ConflictPolicy,
    backups_per_file: usize,
}

#[tauri::command]
pub fn sync_settings(lib: State<'_, Library>) -> SyncSettings {
    SyncSettings { conflict_policy: lib.settings().conflict_policy, backups_per_file: BACKUPS_PER_FILE }
}

#[tauri::command]
pub fn set_conflict_policy(lib: State<'_, Library>, policy: ConflictPolicy) -> Result<(), String> {
    lib.update_config(|c| c.settings.conflict_policy = policy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// An in-memory RomM.
    #[derive(Default)]
    struct Fake {
        saves: Mutex<Vec<(RemoteSave, Vec<u8>)>>,
        fetches: Mutex<usize>,
        clock: Mutex<i64>,
    }

    impl Fake {
        fn put(&self, rom_id: i64, file: &str, bytes: &[u8]) -> RemoteSave {
            let mut clock = self.clock.lock().unwrap();
            *clock += 1;
            let updated_at = format!("2026-12-03T10:00:{:02}Z", *clock);
            let mut saves = self.saves.lock().unwrap();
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
            self.saves.lock().unwrap().iter().find(|(s, _)| s.file_name == file).map(|(_, b)| b.clone())
        }
    }

    impl Remote for Fake {
        async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String> {
            Ok(self.saves.lock().unwrap().iter().filter(|(s, _)| s.rom_id == rom_id).map(|(s, _)| s.clone()).collect())
        }
        async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String> {
            *self.fetches.lock().unwrap() += 1;
            self.saves.lock().unwrap().iter().find(|(s, _)| s.id == save.id).map(|(_, b)| b.clone()).ok_or("gone".into())
        }
        async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String> {
            Ok(self.put(rom_id, file, &bytes))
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

    fn sync(fake: &Fake, root: &Path, policy: ConflictPolicy) -> Report {
        block(sync_rom(fake, root, &rom(), policy, &HashMap::new())).unwrap()
    }

    fn set_mtime(path: &Path, secs: i64) {
        let f = std::fs::File::options().write(true).open(path).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64)).unwrap();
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

        let r = sync(&fake, &root, ConflictPolicy::KeepNewest);
        assert_eq!(r.uploaded.len(), 1);
        assert_eq!(fake.get("Zelda.srm").unwrap(), b"v1");

        // Nothing changed: no transfer and no download to compare.
        let before = *fake.fetches.lock().unwrap();
        let r = sync(&fake, &root, ConflictPolicy::KeepNewest);
        assert!(r.uploaded.is_empty() && r.downloaded.is_empty());
        assert_eq!(*fake.fetches.lock().unwrap(), before);

        // Another device uploads: this one downloads it and keeps a backup of v1.
        fake.put(7, "Zelda.srm", b"v2");
        let r = sync(&fake, &root, ConflictPolicy::KeepLocal);
        assert_eq!(r.downloaded.len(), 1);
        assert_eq!(std::fs::read(dir.join("Zelda.srm")).unwrap(), b"v2");
        let backups = list_backup_entries(&root, &[rom()]);
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].origin, Origin::Device);
        assert_eq!(std::fs::read(backup_path(&root, &backups[0].id).unwrap()).unwrap(), b"v1");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn downloads_saves_missing_on_device() {
        let root = tmp("fresh");
        let fake = Fake::default();
        fake.put(7, "Zelda.srm", b"cloud");
        fake.put(8, "Other.srm", b"not this game");
        let r = sync(&fake, &root, ConflictPolicy::KeepNewest);
        assert_eq!(r.downloaded, vec!["Zelda: Zelda.srm"]);
        assert_eq!(std::fs::read(game_dir(&root, &rom()).join("Zelda.srm")).unwrap(), b"cloud");
        assert!(!game_dir(&root, &rom()).join("Other.srm").exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn conflict_keeps_newest_and_backs_up_the_other() {
        let root = tmp("conflict");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Zelda.srm");
        std::fs::write(&file, b"base").unwrap();
        sync(&fake, &root, ConflictPolicy::KeepNewest);

        // Both sides change. The device's copy is newer than RomM's (10:00:xx on 2026-12-03).
        fake.put(7, "Zelda.srm", b"remote edit");
        std::fs::write(&file, b"local edit").unwrap();
        set_mtime(&file, romm::parse_time("2026-12-04T00:00:00Z").unwrap());
        let r = sync(&fake, &root, ConflictPolicy::KeepNewest);
        assert_eq!(r.uploaded.len(), 1);
        assert_eq!(fake.get("Zelda.srm").unwrap(), b"local edit");
        let b = list_backup_entries(&root, &[rom()]);
        assert_eq!(b[0].origin, Origin::Romm);
        assert_eq!(std::fs::read(backup_path(&root, &b[0].id).unwrap()).unwrap(), b"remote edit");

        // Again, but the device's copy is older: RomM's wins.
        fake.put(7, "Zelda.srm", b"remote again");
        std::fs::write(&file, b"old local").unwrap();
        set_mtime(&file, romm::parse_time("2026-01-01T00:00:00Z").unwrap());
        let r = sync(&fake, &root, ConflictPolicy::KeepNewest);
        assert_eq!(r.downloaded.len(), 1);
        assert_eq!(std::fs::read(&file).unwrap(), b"remote again");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn ask_policy_reports_and_override_settles() {
        let root = tmp("ask");
        let fake = Fake::default();
        let dir = game_dir(&root, &rom());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Zelda.srm"), b"mine").unwrap();
        fake.put(7, "Zelda.srm", b"theirs");

        let r = sync(&fake, &root, ConflictPolicy::Ask);
        assert_eq!(r.conflicts.len(), 1);
        assert_eq!(std::fs::read(dir.join("Zelda.srm")).unwrap(), b"mine");
        assert_eq!(fake.get("Zelda.srm").unwrap(), b"theirs");

        let overrides = HashMap::from([("Zelda.srm".to_string(), ConflictPolicy::KeepRemote)]);
        let r = block(sync_rom(&fake, &root, &rom(), ConflictPolicy::Ask, &overrides)).unwrap();
        assert_eq!(r.downloaded.len(), 1);
        assert_eq!(std::fs::read(dir.join("Zelda.srm")).unwrap(), b"theirs");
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
