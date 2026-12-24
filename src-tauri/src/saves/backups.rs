//! Copies kept of every save before it is replaced: made by syncs and switches, listed and put
//! back from the game's page, cleared from Settings.

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::library::{Library, sanitize};
use crate::romm::{self, Rom};
use crate::storage::Place;
use crate::sync::Keep;

use super::SYNC_LOCK;
use super::exchange::{Report, ready_to_change, sync_games, synced_rom};
use super::files::{game_dir, local_files, write_atomic};
use super::import::put_imported;
use super::records::{META_DIR, meta_dir};

/// Backups kept per save file unless Settings says otherwise; older ones are removed.
pub const BACKUPS_PER_FILE: usize = 10;

/// Backups kept per save file now (Settings > Saves). Each save file, so each emulator's
/// format of a game's save, has its own backups.
static BACKUPS_KEPT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(BACKUPS_PER_FILE);

pub(super) fn backups_kept() -> usize {
    BACKUPS_KEPT.load(std::sync::atomic::Ordering::Relaxed).max(1)
}

/// Takes the backup count from the settings before saves are synced, restored or switched.
pub(super) fn apply_backup_limit(lib: &Library) {
    BACKUPS_KEPT.store(lib.settings().backups_kept(), std::sync::atomic::Ordering::Relaxed);
}

/// Which side a backup was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Device,
    Romm,
}

pub(super) fn backup_dir(saves_root: &Path, rom_id: i64, file: &str) -> PathBuf {
    meta_dir(saves_root).join("backups").join(rom_id.to_string()).join(sanitize(file))
}

/// Copies `bytes` into the backups and drops the oldest beyond the backups kept per file.
pub(crate) fn backup(saves_root: &Path, rom_id: i64, file: &str, origin: Origin, bytes: &[u8]) -> Result<(), String> {
    backup_into(&backup_dir(saves_root, rom_id, file), origin, bytes, backups_kept())
}

/// Copies `bytes` into one file's backup folder, keeping the newest `keep`.
pub(super) fn backup_into(dir: &Path, origin: Origin, bytes: &[u8], keep: usize) -> Result<(), String> {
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

/// Whether the game's own backups of `name` hold exactly these bytes.
pub(crate) fn backed_up_beside(save_dir: &Path, name: &str, bytes: &[u8]) -> bool {
    backup_files(&save_dir.join(LOCAL_BACKUPS).join(sanitize(name))).iter().any(|(_, _, path)| std::fs::read(path).is_ok_and(|b| b == bytes))
}

/// Keeps the latest local save available for recovery, including when RomM is offline.
/// Identical saves do not consume additional backup slots.
pub(super) fn checkpoint_local(dir: &Path) -> Result<(), String> {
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

pub(super) fn backup_files(dir: &Path) -> Vec<(i64, Origin, PathBuf)> {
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
    /// When the save in it was made, which a later copy of the same save keeps; listed for one
    /// game's backups only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at: Option<i64>,
    /// The save's sha1, so a backup that holds the save in use is shown once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

pub(super) fn list_backup_entries(root: &Path, roms: &[Rom]) -> Vec<BackupEntry> {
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
                    saved_at: None,
                    content: None,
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
                            entries.push(BackupEntry { id: format!("local:{rel}"), game_id: id.clone(), game: game.title.clone(), file_name: name.clone(), origin, created, size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0), saved_at: None, content: None });
                        }
                    }
                }
            }
        }
        if let Some(id) = &id {
            stamp_saved_at(&root, entries.iter_mut().filter(|b| &b.game_id == id).collect());
        }
        entries.sort_by(|a, b| b.created.cmp(&a.created));
        entries
    }).await.map_err(|e| e.to_string())
}

/// Fills in when one game's backups were saved, and what they hold.
fn stamp_saved_at(root: &Path, entries: Vec<&mut BackupEntry>) {
    let paths: Vec<Option<PathBuf>> = entries
        .iter()
        .map(|b| match b.id.strip_prefix("local:") {
            Some(rel) => Some(root.join(rel)),
            None => backup_path(root, &b.id).ok(),
        })
        .collect();
    let files: Vec<(&Path, i64)> = entries.iter().zip(&paths).filter_map(|(b, p)| Some((p.as_deref()?, b.created))).collect();
    let mut stamps = super::saved_at(root, &files).into_iter();
    for (b, _) in entries.into_iter().zip(&paths).filter(|(_, p)| p.is_some()) {
        if let Some((sha1, at)) = stamps.next().flatten() {
            b.saved_at = Some(at);
            b.content = Some(sha1);
        }
    }
}

/// Turns a backup id back into a path, refusing anything that leaves the backups folder.
pub(super) fn backup_path(root: &Path, id: &str) -> Result<PathBuf, String> {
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
            ready_to_change(&lib)?;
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
        ready_to_change(&lib)?;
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

/// Keeps only the newest `keep` backups of every save file.
pub(super) fn prune_all_backups(saves_root: &Path, keep: usize) {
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
pub(super) fn clear_backups(saves_root: &Path, delete: bool) -> BackupTotal {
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
