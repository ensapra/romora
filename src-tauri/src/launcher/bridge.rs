//! Moves save files between where an emulator writes them and the game's Romora save
//! folder, which save sync keeps in step with RomM. Catalog entries say where their saves
//! live with `[[saves]]`; entries without one are expected to write to `{saves}` directly.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::catalog::SaveLocation;

/// Extensions of in-game save files (battery saves, memory cards). Save states are left
/// out on purpose: they belong to one emulator version.
const SAVE_EXTENSIONS: &[&str] = &["sav", "srm", "eep", "fla", "sra", "mpk", "dsv", "mcd", "mcr", "rtc", "nv", "ram", "eeprom", "flash"];

/// Folder values for `[[saves]]` paths.
pub struct Where<'a> {
    pub install: &'a Path,
    pub rom: &'a Path,
}

/// The emulator's save folder for this platform, or None when the entry has no usable one.
pub fn folder(locations: &[SaveLocation], platform: &str, at: &Where) -> Option<PathBuf> {
    let loc = crate::catalog::platform_ids(platform)
        .chain(["*"])
        .find_map(|p| locations.iter().find(|l| l.platform == p))?;
    let rom_dir = at.rom.parent()?;
    let path = loc
        .path
        .replace("{install}", &at.install.to_string_lossy())
        .replace("{rom_dir}", &rom_dir.to_string_lossy());
    // `{data}` and anything else unknown: not supported yet, so do nothing rather than guess.
    (!path.contains('{') && !path.contains("..")).then(|| PathBuf::from(path))
}

fn rom_stem(rom: &Path) -> String {
    rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Save files for this game in `dir`: `<rom name>.<save extension>`, never the ROM itself.
pub fn game_saves(dir: &Path, rom: &Path) -> Vec<PathBuf> {
    let stem = rom_stem(rom).to_lowercase();
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p != rom)
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == stem)
                && SAVE_EXTENSIONS.contains(&ext.as_str())
                && !name.starts_with('.')
        })
        .collect();
    out.sort();
    out
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}

/// Copies `from` over `to` when `to` is missing or older, keeping the modified time so
/// "keep newest" sync keeps working. Returns whether it copied.
fn copy_if_newer(from: &Path, to: &Path) -> Result<bool, String> {
    let (src, dst) = (modified(from), modified(to));
    if dst.is_some() && src <= dst {
        return Ok(false);
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    }
    let tmp = to.with_extension("romora-tmp");
    std::fs::copy(from, &tmp).map_err(|e| format!("Could not copy {}: {e}", from.display()))?;
    if let Some(t) = src {
        let _ = std::fs::File::options().write(true).open(&tmp).and_then(|f| f.set_modified(t));
    }
    std::fs::rename(&tmp, to).map_err(|e| format!("Could not replace {}: {e}", to.display()))?;
    Ok(true)
}

/// Before launch: puts the game's synced saves where the emulator reads them.
pub fn put_in_place(save_dir: &Path, emulator_dir: &Path, rom: &Path) -> Result<usize, String> {
    let mut n = 0;
    for file in game_saves(save_dir, rom) {
        n += usize::from(copy_if_newer(&file, &emulator_dir.join(file.file_name().unwrap_or_default()))?);
    }
    Ok(n)
}

/// After the game: brings the emulator's saves back to the game's save folder for sync.
pub fn collect(emulator_dir: &Path, save_dir: &Path, rom: &Path) -> Result<usize, String> {
    let mut n = 0;
    for file in game_saves(emulator_dir, rom) {
        n += usize::from(copy_if_newer(&file, &save_dir.join(file.file_name().unwrap_or_default()))?);
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-bridge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn loc(platform: &str, path: &str) -> SaveLocation {
        SaveLocation { platform: platform.into(), path: path.into() }
    }

    #[test]
    fn resolves_save_folders() {
        let at = Where { install: Path::new("/emu/snes9x"), rom: Path::new("/games/snes/Mario.sfc") };
        let locs = [loc("windows-x86_64", "{install}/Saves"), loc("*", "{rom_dir}")];
        assert_eq!(folder(&locs, "windows-x86_64", &at), Some(PathBuf::from("/emu/snes9x/Saves")));
        assert_eq!(folder(&locs, "linux-x86_64", &at), Some(PathBuf::from("/games/snes")));
        assert_eq!(folder(&[loc("*", "{data}/x")], "linux-x86_64", &at), None);
        assert_eq!(folder(&[], "linux-x86_64", &at), None);
    }

    #[test]
    fn finds_only_this_games_saves() {
        let dir = tmp("find");
        for f in ["Mario.sfc", "Mario.srm", "Mario.state", "Zelda.srm", ".Mario.sav", "Mario.sav"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let rom = dir.join("Mario.sfc");
        let names: Vec<String> = game_saves(&dir, &rom).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Mario.sav", "Mario.srm"]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn round_trip_keeps_the_newest_copy() {
        let saves = tmp("saves");
        let emu = tmp("emu");
        let rom = Path::new("/games/gba/Pokemon.gba");
        std::fs::write(saves.join("Pokemon.sav"), b"synced").unwrap();

        assert_eq!(put_in_place(&saves, &emu, rom).unwrap(), 1);
        assert_eq!(std::fs::read(emu.join("Pokemon.sav")).unwrap(), b"synced");
        // Same time on both sides: nothing to do.
        assert_eq!(put_in_place(&saves, &emu, rom).unwrap(), 0);

        // The game writes a newer save; it comes back for sync.
        let later = SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::write(emu.join("Pokemon.sav"), b"played").unwrap();
        std::fs::File::options().write(true).open(emu.join("Pokemon.sav")).unwrap().set_modified(later).unwrap();
        assert_eq!(collect(&emu, &saves, rom).unwrap(), 1);
        assert_eq!(std::fs::read(saves.join("Pokemon.sav")).unwrap(), b"played");
        assert_eq!(modified(&saves.join("Pokemon.sav")), Some(later));

        std::fs::remove_dir_all(saves).ok();
        std::fs::remove_dir_all(emu).ok();
    }
}
