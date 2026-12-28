//! Bringing in a save file the player has, named the way the game's program wants it.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter, State};

use crate::library::{Library, sanitize};
use crate::storage::Place;
use crate::sync::Keep;

use super::SYNC_LOCK;
use super::backups::{Origin, back_up_beside, backup};
use super::exchange::{Report, ready_to_change, sync_games, synced_rom};
use super::files::{SAVE_FORMATS, write_atomic};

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
pub(super) fn imported(picked: &Path, bytes: Vec<u8>, rom: &Path, takes: &Takes) -> Result<Vec<(String, Vec<u8>)>, String> {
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

/// Whether `path` is the game's save by its name (`stem`: the game's, in lower case).
pub(crate) fn is_games_own(path: &Path, stem: &str) -> bool {
    path.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == stem) && !crate::save_files::is_zip(path)
}

/// Whether `path`, or the ZIP it is, holds one save with a type the emulator `reads`.
pub(crate) fn holds_save_for(path: &Path, rom: &Path, reads: &dyn Fn(&str) -> bool) -> bool {
    let names = match crate::save_files::is_zip(path) {
        true => std::fs::read(path).ok().and_then(|bytes| imported(path, bytes, rom, &Takes::File(None)).ok()).unwrap_or_default().into_iter().map(|(n, _)| n).collect(),
        false => vec![path.file_name().unwrap_or_default().to_string_lossy().into_owned()],
    };
    names.iter().any(|n| n.rsplit_once('.').is_some_and(|(_, ext)| reads(ext)))
}

/// A save that reached the folder under another name (uploaded to RomM by hand) is copied to
/// the name the emulator reads, when the game has none there yet. Of several files, the only
/// one with a type it `reads`. Returns whether it did.
pub(crate) fn name_for_emulator(dir: &Path, rom: &Path, ext: &str, reads: &dyn Fn(&str) -> bool) -> Result<bool, String> {
    let stem = rom.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut files = crate::save_files::others(dir);
    if stem.is_empty() || files.iter().any(|p| is_games_own(p, &stem)) {
        return Ok(false);
    }
    files.retain(|p| !crate::save_files::is_skipped(p));
    if files.len() > 1 {
        files.retain(|p| holds_save_for(p, rom, reads));
    }
    // Several can't be told apart: the player is asked which one it is.
    let [only] = files.as_slice() else { return Ok(false) };
    let bytes = std::fs::read(only).map_err(|e| format!("Could not read {}: {e}", only.display()))?;
    for (name, bytes) in imported(only, bytes, rom, &Takes::File(Some(ext.into())))? {
        write_atomic(&dir.join(name), &bytes)?;
    }
    Ok(true)
}

/// Puts `bytes` in `dir` as `name`, keeping what was there: in the backups when the game is on
/// RomM, else beside it as `<name>.<time>.bak` (never synced or read by an emulator).
pub(super) fn put_imported(saves_root: &Path, dir: &Path, name: &str, bytes: &[u8], rom_id: Option<i64>) -> Result<(), String> {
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
        ready_to_change(&lib)?;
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
