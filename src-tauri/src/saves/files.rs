//! The save files in a game's folder: listing them, writing them safely, and which of them are
//! copies of the same save in another emulator's format.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tauri::{Emitter, Manager};

use crate::library::sanitize;
use crate::romm::{self, RemoteSave, Rom};

use super::backups::{Origin, backup};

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

pub(super) fn mtime(meta: &std::fs::Metadata) -> i64 {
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
pub(super) fn newest_by_name(remote: Vec<RemoteSave>) -> BTreeMap<String, RemoteSave> {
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

/// Battery-save file types that hold the same in-game save, written by different emulators
/// (mGBA `.sav`, RetroArch `.srm`, BizHawk `.SaveRAM`, DeSmuME `.dsv`). Two of these for one
/// game are two copies of one save, so only one is kept. Types that sit next to each other
/// on purpose (`.rtc` clocks, N64 `.eep` + `.mpk`) are left out.
pub(super) const SAVE_FORMATS: &[&str] = &["sav", "srm", "saveram", "dsv"];

/// Which save a file is a copy of: its lower-case name without the extension, when it is a
/// battery save. Files with the same slot are the same save in different formats.
pub(crate) fn save_slot(name: &str) -> Option<String> {
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && SAVE_FORMATS.contains(&ext.to_ascii_lowercase().as_str())).then(|| stem.to_lowercase())
}

/// File names that lost to a newer copy of the same save in another format, on the device or
/// on RomM. Within a slot, the most recently changed file wins; on a tie, one on this device.
pub(super) fn superseded(local: &BTreeMap<String, PathBuf>, remote: &BTreeMap<String, RemoteSave>, kept: &BTreeSet<String>) -> BTreeSet<String> {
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

/// Whether this device has a save in a game's save folder.
pub fn has_save(dir: &Path) -> bool {
    !local_files(dir).is_empty()
}
