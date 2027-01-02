//! The sync itself: compares a game's save files with RomM's, and moves each one the way
//! [`crate::sync::decide`] says.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::library::{Library, sanitize};
use crate::romm::{self, Rom};
use crate::storage::Place;
use crate::sync::{Keep, SaveState, SyncAction, decide};

use super::SYNC_LOCK;
use super::backups::{Origin, apply_backup_limit, backup, checkpoint_local};
use super::files::{game_dir, local_files, mtime, newest_by_name, sha1_hex, superseded, write_atomic};
use super::records::{Record, load_records, record_key, save_records};
use super::remote::{InDownloads, Remote, Transfers};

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

/// Syncs every save file of one game. `answers` holds the player's choice for files they
/// were asked about (a conflict, or a save gone from RomM).
#[cfg(test)]
pub async fn sync_rom(
    remote: &impl Remote,
    saves_root: &Path,
    rom: &Rom,
    answers: &HashMap<String, Keep>,
) -> Result<Report, String> {
    sync_rom_reporting(remote, saves_root, rom, answers, &super::NoTransfers).await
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
        let replaced = action == SyncAction::AskRemoved && !remote.can_be_gone(rom.id, name);
        // An older version of a save that RomM keeps in the playthrough's history, brought here
        // by an earlier sync under its tagged name: it goes to that save's backups (with the time
        // RomM had it) instead of staying beside it as a save of its own.
        let base = crate::save_files::untagged(name);
        if replaced && base != *name && (local.contains_key(&base) || remote_saves.contains_key(&base)) {
            if let (Some(path), Some(bytes)) = (local.get(name), &local_bytes) {
                backup(saves_root, rom.id, &base, Origin::Romm, bytes)?;
                if let Some(at) = record.as_ref().and_then(|r| romm::parse_time(&r.remote_updated_at)) {
                    super::remember_saved_at(saves_root, &sha1_hex(bytes), at);
                }
                std::fs::remove_file(path).map_err(|e| format!("Could not move {} to backups: {e}", path.display()))?;
            }
            records.remove(&key);
            save_records(saves_root, &records)?;
            continue;
        }
        if replaced {
            action = if unchanged { SyncAction::Nothing } else { SyncAction::Upload };
        } else if action == SyncAction::Nothing && local_state.is_some() && remote_state.is_some() && remote.wants(rom.id, name) {
            action = SyncAction::Upload;
        }
        match action {
            SyncAction::Nothing => {
                if let (Some(l), Some(r)) = (&local_state, r) {
                    records.insert(key, Record { sha1: l.sha1.clone(), remote_updated_at: r.updated_at.clone(), local_only: false });
                }
                if let (Some(l), Some(rs)) = (&local_state, &remote_state) {
                    if l.sha1 == rs.sha1 {
                        super::remember_saved_at(saves_root, &l.sha1, rs.modified);
                    }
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
                    let at = remote.store(rom.id, name, bytes).await?.updated_at;
                    super::uploads::sent(saves_root, rom, &at);
                    Ok(at)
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
                let sha1 = sha1_hex(&bytes);
                // Shown as made when RomM got it, not when it arrived here.
                super::remember_saved_at(saves_root, &sha1, romm::parse_time(&r.updated_at).unwrap_or(0));
                records.insert(key, Record { sha1, remote_updated_at: r.updated_at.clone(), local_only: false });
                report.downloaded.push(format!("{game}: {name}"));
            }
            SyncAction::AskPlayer => report.conflicts.push(asked(remote_state.as_ref().map(|s| s.modified).unwrap_or(0))),
        }
        // Keep progress even if a later file fails.
        save_records(saves_root, &records)?;
    }
    Ok(report)
}

/// Before changing saves, with SYNC_LOCK held: how many backups to keep, and whether the saves
/// folder is staying where it is.
pub(crate) fn ready_to_change(lib: &Library) -> Result<(), String> {
    apply_backup_limit(lib);
    if lib.moving.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("A storage folder is being moved. Try again when it is done.".into());
    }
    Ok(())
}

pub(crate) async fn sync_games(lib: &Library, roms: Vec<Rom>, answers: HashMap<String, Keep>) -> Result<Report, String> {
    let _guard = SYNC_LOCK.lock().await;
    ready_to_change(lib)?;
    let auth = lib.romm_auth().await?;
    let root = lib.folder(Place::Saves);
    let mut report = Report::default();
    for rom in roms {
        // The game's playthrough on servers with channels (RomM 5.5+), else plain saves.
        let synced = match crate::playthroughs::remote_for(&auth, &root, &rom).await {
            Ok(remote) => sync_rom_reporting(&remote, &root, &rom, &answers, &InDownloads(lib.app())).await,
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

pub(super) async fn rom_for(lib: &Library, game_id: &str) -> Result<Rom, String> {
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
pub async fn sync_game(lib: &Library, game_id: &str) -> Result<Report, String> {
    {
        let _guard = SYNC_LOCK.lock().await;
        ready_to_change(lib)?;
        // Save-only library entries have no playable file; normal games always do.
        if let Ok(game) = lib.game_file(game_id).await { checkpoint_local(&game.save_dir)?; }
    }
    if !lib.saves_on_romm() {
        return Ok(Report::default());
    }
    let Some(rom) = synced_rom(lib, game_id).await? else { return Ok(Report::default()) };
    let report = sync_games(lib, vec![rom], HashMap::new()).await?;
    if let Some(app) = lib.app() {
        let _ = app.emit("saves-synced", &report);
    }
    Ok(report)
}

/// The file name of a game's most recent save: in `dir` on this device, else on RomM.
pub async fn latest_save(lib: &Library, game_id: &str, dir: &Path) -> Option<String> {
    let files: Vec<std::path::PathBuf> = local_files(dir).into_values().collect();
    // By when each save was made: a copied or downloaded file has a newer time of its own.
    let made = super::made_at(&lib.folder(Place::Saves), &files);
    let local = made.into_iter().max_by_key(|(_, at)| *at).and_then(|(path, _)| Some(path.file_name()?.to_string_lossy().into_owned()));
    if local.is_some() || !lib.saves_on_romm() {
        return local;
    }
    let rom = synced_rom(lib, game_id).await.ok()??;
    let auth = lib.romm_auth().await.ok()?;
    let remote = crate::playthroughs::remote_for(&auth, &lib.folder(Place::Saves), &rom).await.ok()?;
    let remote = newest_by_name(remote.list(rom.id).await.ok()?);
    remote.into_iter().max_by_key(|(_, s)| romm::parse_time(&s.updated_at).unwrap_or(0)).map(|(name, _)| name)
}

/// Syncs one game's saves now.
#[tauri::command]
pub async fn sync_game_saves(lib: State<'_, Library>, id: String) -> Result<Report, String> {
    sync_game(&lib, &id).await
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
