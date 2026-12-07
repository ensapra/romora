//! Moves save files between where an emulator writes them and the game's Romora save
//! folder, which save sync keeps in step with RomM. Catalog entries say where their saves
//! live with `[[saves]]`; entries without one are expected to write to `{saves}` directly.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::catalog::{SaveLocation, SaveMatching};

/// Extensions of in-game save files (battery saves, memory cards). Save states are left
/// out on purpose: they belong to one emulator version.
const SAVE_EXTENSIONS: &[&str] = &["sav", "srm", "eep", "fla", "sra", "mpk", "dsv", "mcd", "mcr", "rtc", "nv", "ram", "eeprom", "flash"];

/// Folder values for `[[saves]]` paths.
pub struct Where<'a> {
    pub install: &'a Path,
    /// The folder of the program Romora starts (its working folder).
    pub program_dir: &'a Path,
    pub rom: &'a Path,
    /// Android: Romora's shared folder, for `{shared}`.
    pub shared: Option<&'a Path>,
}

/// Where an emulator keeps this game's saves, and how to tell them apart.
#[derive(Debug, Clone, PartialEq)]
pub struct Bridge {
    pub dir: PathBuf,
    pub matching: SaveMatching,
    /// `Tree`: the archive's file name in the game's save folder, the same on every device.
    pub archive: Option<String>,
}

/// The emulator's save folder for this platform, or None when the entry has no usable one.
pub fn folder(locations: &[SaveLocation], platform: &str, at: &Where) -> Option<Bridge> {
    let loc = crate::catalog::platform_ids(platform)
        .chain(["*"])
        .find_map(|p| locations.iter().find(|l| l.platform == p))?;
    let rom_dir = at.rom.parent()?;
    let path = loc
        .path
        .replace("{install}", &at.install.to_string_lossy())
        .replace("{program_dir}", &at.program_dir.to_string_lossy())
        .replace("{rom_dir}", &rom_dir.to_string_lossy());
    // Android: `{shared}` is Romora's folder in shared storage, `{storage}` that storage's root.
    let path = match at.shared {
        Some(shared) => {
            let path = path.replace("{shared}", &shared.to_string_lossy());
            match shared.parent() {
                Some(storage) => path.replace("{storage}", &storage.to_string_lossy()),
                None => path,
            }
        }
        None => path,
    };
    // Named after the location as the entry gives it, so every device finds the same archive.
    let archive = (loc.matching == SaveMatching::Tree).then(|| {
        let hash = loc.path.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        format!("port-{hash:016x}.romora-saves.zip")
    });
    // `{data}` and anything else unknown: not supported yet, so do nothing rather than guess.
    (!path.contains('{') && !path.contains("..")).then(|| Bridge { dir: PathBuf::from(path), matching: loc.matching, archive })
}

/// Whether a file name is one sync and the bridge leave alone (hidden, temporary, archives
/// of a port's save tree).
fn skipped(name: &str) -> bool {
    name.starts_with('.') || name.ends_with(".romora-tmp") || name.ends_with(".tmp") || name.ends_with(".bak") || name.ends_with(".romora-saves.zip")
}

/// Every save file directly in `dir`, for emulators that name saves their own way.
fn all_saves(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && !skipped(&p.file_name().unwrap_or_default().to_string_lossy()))
        .collect();
    out.sort();
    out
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
pub fn put_in_place(save_dir: &Path, bridge: &Bridge, rom: &Path) -> Result<usize, String> {
    let files = match (bridge.matching, &bridge.archive) {
        (SaveMatching::Tree, Some(archive)) => return super::tree_saves::unpack(&save_dir.join(archive), &bridge.dir),
        (SaveMatching::Rom, _) => game_saves(save_dir, rom),
        // The game's own folder only holds this game's saves.
        (SaveMatching::Changed | SaveMatching::Tree, _) => all_saves(save_dir),
    };
    let mut n = 0;
    for file in files {
        n += usize::from(copy_if_newer(&file, &bridge.dir.join(file.file_name().unwrap_or_default()))?);
    }
    Ok(n)
}

/// After the game: brings the emulator's saves back to the game's save folder for sync.
/// `since` is when the game started: with `Changed` matching, files written from then on are
/// this game's.
pub fn collect(bridge: &Bridge, save_dir: &Path, rom: &Path, since: SystemTime) -> Result<usize, String> {
    let files = match (bridge.matching, &bridge.archive) {
        (SaveMatching::Tree, Some(archive)) => {
            return super::tree_saves::pack(&bridge.dir, &save_dir.join(archive)).map(usize::from);
        }
        (SaveMatching::Rom, _) => game_saves(&bridge.dir, rom),
        (SaveMatching::Changed | SaveMatching::Tree, _) => {
            all_saves(&bridge.dir).into_iter().filter(|f| modified(f).is_some_and(|t| t >= since)).collect()
        }
    };
    let mut n = 0;
    for file in files {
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
        SaveLocation { platform: platform.into(), path: path.into(), matching: SaveMatching::Rom }
    }

    #[test]
    fn resolves_save_folders() {
        let at = Where { install: Path::new("/emu/snes9x"), program_dir: Path::new("/emu/snes9x/bin"), rom: Path::new("/games/snes/Mario.sfc"), shared: None };
        let locs = [loc("windows-x86_64", "{install}/Saves"), loc("*", "{rom_dir}")];
        let dir = |p: &str| Some(Bridge { dir: PathBuf::from(p), matching: SaveMatching::Rom, archive: None });
        assert_eq!(folder(&locs, "windows-x86_64", &at), dir("/emu/snes9x/Saves"));
        assert_eq!(folder(&locs, "linux-x86_64", &at), dir("/games/snes"));
        assert_eq!(folder(&[loc("*", "{program_dir}/NVRAM")], "linux-x86_64", &at), dir("/emu/snes9x/bin/NVRAM"));
        assert_eq!(folder(&[loc("*", "{data}/x")], "linux-x86_64", &at), None);
        assert_eq!(folder(&[], "linux-x86_64", &at), None);
    }

    #[test]
    fn android_storage_folders_sync_as_a_tree() {
        let at = Where { install: Path::new(""), program_dir: Path::new(""), rom: Path::new("/r/Snap.z64"), shared: Some(Path::new("/storage/emulated/0/Romora")) };
        let tree = SaveLocation { platform: "android".into(), path: "{storage}/Snap64/saves".into(), matching: SaveMatching::Tree };
        let b = folder(&[tree.clone()], "android", &at).unwrap();
        assert_eq!(b.dir, PathBuf::from("/storage/emulated/0/Snap64/saves"));
        let name = b.archive.unwrap();
        assert!(name.starts_with("port-") && name.ends_with(".romora-saves.zip"));
        // Without "All files access" there is no shared folder, so nothing is guessed.
        let none = Where { shared: None, ..at };
        assert_eq!(folder(&[tree], "android", &none), None);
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

        let bridge = Bridge { dir: emu.clone(), matching: SaveMatching::Rom, archive: None };
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap(), 1);
        assert_eq!(std::fs::read(emu.join("Pokemon.sav")).unwrap(), b"synced");
        // Same time on both sides: nothing to do.
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap(), 0);

        // The game writes a newer save; it comes back for sync.
        let later = SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::write(emu.join("Pokemon.sav"), b"played").unwrap();
        std::fs::File::options().write(true).open(emu.join("Pokemon.sav")).unwrap().set_modified(later).unwrap();
        assert_eq!(collect(&bridge, &saves, rom, SystemTime::UNIX_EPOCH).unwrap(), 1);
        assert_eq!(std::fs::read(saves.join("Pokemon.sav")).unwrap(), b"played");
        assert_eq!(modified(&saves.join("Pokemon.sav")), Some(later));

        std::fs::remove_dir_all(saves).ok();
        std::fs::remove_dir_all(emu).ok();
    }

    #[test]
    fn changed_matching_takes_what_the_game_wrote() {
        let saves = tmp("changed-saves");
        let emu = tmp("changed-emu");
        let rom = Path::new("/games/n64/Mario Kart 64 (USA).z64");
        let bridge = Bridge { dir: emu.clone(), matching: SaveMatching::Changed, archive: None };
        let set_time = |p: &Path, t: SystemTime| std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(3600);

        // The game's synced save goes in under its own name, archives and hidden files don't.
        std::fs::write(saves.join("MARIOKART64-abc.eep"), b"synced").unwrap();
        set_time(&saves.join("MARIOKART64-abc.eep"), old);
        std::fs::write(saves.join("port.romora-saves.zip"), b"zip").unwrap();
        std::fs::write(saves.join(".hidden"), b"x").unwrap();
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap(), 1);
        assert!(emu.join("MARIOKART64-abc.eep").is_file());
        assert!(!emu.join("port.romora-saves.zip").exists());

        // Another game's save from before this session stays behind.
        std::fs::write(emu.join("ZELDA-def.sra"), b"other").unwrap();
        set_time(&emu.join("ZELDA-def.sra"), old);
        let started = SystemTime::now() - std::time::Duration::from_secs(5);
        std::fs::write(emu.join("MARIOKART64-abc.eep"), b"played").unwrap();
        assert_eq!(collect(&bridge, &saves, rom, started).unwrap(), 1);
        assert_eq!(std::fs::read(saves.join("MARIOKART64-abc.eep")).unwrap(), b"played");
        assert!(!saves.join("ZELDA-def.sra").exists());

        std::fs::remove_dir_all(saves).ok();
        std::fs::remove_dir_all(emu).ok();
    }
}
