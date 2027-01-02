//! The player picked which copy of a game's save to play with.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use tauri::{AppHandle, Emitter, State};

use crate::library::{Library, sanitize};
use crate::romm::Rom;
use crate::storage::Place;
use crate::sync::Keep;

use super::SYNC_LOCK;
use super::backups::{Origin, back_up_beside, backup};
use super::exchange::{Report, ready_to_change, rom_for, sync_games, synced_rom};
use super::files::{game_dir, local_files, newest_by_name, save_slot, sha1_hex, write_atomic};
use super::import::{Takes, imported, put_imported};
use super::records::{Record, load_records, record_key, save_records};
use super::remote::{Remote, Romm};

/// Makes one copy of a game's save (one emulator's format) the one in use: it comes to this
/// device as the newest file and is stored on RomM again as the newest, so the next sync keeps
/// it and sets the other formats aside (into the backups on this device; RomM keeps them).
pub(super) async fn use_copy(remote: &impl Remote, saves_root: &Path, rom: &Rom, file: &str) -> Result<Vec<String>, String> {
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
    super::uploads::sent(saves_root, rom, &stored.updated_at);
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
                ready_to_change(&lib)?;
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
        ready_to_change(&lib)?;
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

/// The player answered which save to play with (`SaveQuestion::unused`): `keep` is one of
/// `files`, or None for the progress there is. The others aren't asked about again, and stay.
#[tauri::command]
pub async fn settle_unused_saves(app: AppHandle, lib: State<'_, Library>, id: String, keep: Option<String>, files: Vec<String>) -> Result<Report, String> {
    let game = lib.game_file(&id).await?;
    let own = crate::launcher::save_archive(&app, &game).await;
    {
        let _guard = SYNC_LOCK.lock().await;
        ready_to_change(&lib)?;
        let held = local_files(&game.save_dir);
        let others: Vec<String> = files.into_iter().filter(|f| Some(f) != keep.as_ref() && held.contains_key(f)).collect();
        crate::save_files::skip(&game.save_dir, &others)?;
        if let (Some(keep), Some(own)) = (keep.as_deref().filter(|k| k.ends_with(crate::save_files::ARCHIVE) && held.contains_key(*k)), &own) {
            // Another program's save: it goes over this one's at the next start.
            crate::save_files::join(&game.save_dir, &[own.as_str(), keep])?;
            return Ok(Report::default());
        }
    }
    match keep {
        Some(keep) => use_save(app, lib, id, keep).await,
        None => Ok(Report::default()),
    }
}

/// Which of the save folder's files the next start uses, for the way the game is played.
pub(crate) fn in_use(dir: &Path, names: &[String], rom: &Path, takes: &Takes, archive: Option<&str>) -> BTreeSet<String> {
    if let Some(archive) = archive {
        let pending = crate::save_files::next_in(&dir.join(archive), *takes != Takes::GameFolders).unwrap_or_default();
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
pub(super) fn use_local(saves_root: &Path, dir: &Path, name: &str, rom: &Path, takes: &Takes, archive: Option<&str>, rom_id: Option<i64>) -> Result<Vec<String>, String> {
    let path = dir.join(name);
    if let Some(archive) = archive {
        if name == archive {
            crate::save_files::took(dir)?;
            // Nor does another program's newer save go over it.
            let others: Vec<String> = local_files(dir).into_keys().filter(|n| n != archive && n.ends_with(crate::save_files::ARCHIVE)).collect();
            if !others.is_empty() {
                crate::save_files::skip(dir, &others)?;
            }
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
