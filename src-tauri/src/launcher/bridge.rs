//! Moves save files between where an emulator writes them and the game's Romora save
//! folder, which save sync keeps in step with RomM. Catalog entries say where their saves
//! live with `[[saves]]`; entries without one are expected to write to `{saves}` directly.

use std::path::{Path, PathBuf};

use crate::wildcard::wildcard;
use std::time::SystemTime;

use crate::catalog::{SaveFind, SaveLocation, SaveMatching};
pub use super::tree_saves::Unpacked;

/// Extensions of in-game save files (battery saves, memory cards). Save states are left
/// out on purpose: they belong to one emulator version.
pub(super) const SAVE_EXTENSIONS: &[&str] = &["sav", "srm", "eep", "fla", "sra", "mpk", "dsv", "mcd", "mcr", "rtc", "nv", "ram", "eeprom", "flash"];

/// Folder values for `[[saves]]` paths.
pub struct Where<'a> {
    pub install: &'a Path,
    /// The folder of the program Romora starts (its working folder).
    pub program_dir: &'a Path,
    pub rom: &'a Path,
    /// The game's console (RomM slug), for locations that only cover some consoles.
    pub system: &'a str,
    /// Android: Romora's shared folder, for `{shared}`.
    pub shared: Option<&'a Path>,
    /// Android: Romora's private copy of the app's shared folder, for `{provider}`.
    pub provider: Option<&'a Path>,
    /// Android: the app's own folders, for `{app_files}` and `{app_data}`; known only for
    /// apps in Romora's app container.
    pub app_files: Option<&'a crate::platform::container::AppFolders>,
}

/// Where an emulator keeps this game's saves, and how to tell them apart.
#[derive(Debug, Clone, PartialEq)]
pub struct Bridge {
    pub dir: PathBuf,
    pub matching: SaveMatching,
    /// `Tree` and `GameFolders`: the archive's file name in the game's save folder, the same
    /// on every device.
    pub archive: Option<String>,
}

/// How deep `find` looks under its search folder.
const FIND_DEPTH: usize = 2;

/// The entry's save location for this platform and console.
pub fn location<'l>(locations: &'l [SaveLocation], platform: &str, system: &str) -> Option<&'l SaveLocation> {
    crate::catalog::platform_ids(platform)
        .chain(["*"])
        // One made for this console wins over the general one.
        .find_map(|p| locations.iter().filter(|l| l.platform == p && l.covers(system)).min_by_key(|l| l.systems.is_empty()))
}

/// The save location to use here: for an app in Romora's app container, its own files folder
/// (`{app_files}`) wins when the entry gives one; elsewhere that folder is locked, so such
/// locations are left out.
///
/// On Android a location is only usable where Romora can reach it: in shared storage, through
/// the app's shared folder (`{provider}`), or in the app's own folders for an app in the
/// container. One rule for before and after the game, so both use the same folder.
pub fn reachable<'l>(locations: &'l [SaveLocation], platform: &str, at: &Where) -> Option<&'l SaveLocation> {
    let android = platform == "android";
    let usable = |l: &SaveLocation, own: bool| match own {
        true => l.in_app_files(),
        false => !l.in_app_files() && (!android || l.in_shared_storage() || l.provider.is_some()),
    };
    let pick = |own: bool| {
        crate::catalog::platform_ids(platform)
            .chain(["*"])
            .find_map(|p| locations.iter().filter(|l| l.platform == p && l.covers(at.system) && usable(l, own)).min_by_key(|l| l.systems.is_empty()))
    };
    match at.app_files {
        Some(_) => pick(true).or_else(|| pick(false)),
        None => pick(false),
    }
}

/// `path` with the folder placeholders filled in, or None when one is unknown here.
fn fill(path: &str, at: &Where) -> Option<String> {
    let rom_dir = at.rom.parent()?;
    let path = path
        .replace("{install}", &at.install.to_string_lossy())
        .replace("{program_dir}", &at.program_dir.to_string_lossy())
        .replace("{rom_dir}", &rom_dir.to_string_lossy());
    let path = crate::autosetup::own_folders(at.install).iter().fold(path, |path, (name, dir)| path.replace(&format!("{{{name}}}"), &dir.to_string_lossy()));
    let path = match at.provider {
        Some(copy) => path.replace("{provider}", &copy.to_string_lossy()),
        None => path,
    };
    let path = match at.app_files {
        Some(own) => path.replace("{app_files}", &own.files.to_string_lossy()).replace("{app_data}", &own.data.to_string_lossy()),
        None => path,
    };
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
    // The game disc's region folder (GameCube ports keep one memory card per region); any of
    // them when the disc can't be read.
    let path = match path.contains("{disc_region}") {
        true => path.replace("{disc_region}", crate::recomp::identity::disc_region(at.rom).unwrap_or("USA|EUR|JAP")),
        false => path,
    };
    // `{data}` and anything else unknown: not supported yet, so do nothing rather than guess.
    (!path.contains('{') && !path.contains("..")).then_some(path)
}

/// Whether a path segment is a pattern: `*` stands for any run of characters, and `a|b`
/// lists the names it may be (`USA|EUR|JAP`).
fn is_pattern(segment: &str) -> bool {
    segment.contains('*') || segment.contains('|')
}

fn segment_matches(pattern: &str, name: &str) -> bool {
    pattern.split('|').any(|p| wildcard(p, name))
}

/// `path` with each pattern segment replaced by the folder there that matches: one the rest
/// of the path is already in wins (the most recently changed when several), else the most
/// recently changed match. A list of names with no match yet stands for its first name.
/// None when a `*` segment matches nothing yet.
fn expand(path: &str) -> Option<PathBuf> {
    let parts: Vec<String> = Path::new(path).components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    expand_from(PathBuf::new(), &parts)
}

fn expand_from(mut out: PathBuf, parts: &[String]) -> Option<PathBuf> {
    let Some(at) = parts.iter().position(|p| is_pattern(p)) else {
        out.extend(parts);
        return Some(out);
    };
    out.extend(&parts[..at]);
    let (pattern, rest) = (&parts[at], &parts[at + 1..]);
    let mut matches: Vec<(Option<SystemTime>, PathBuf)> = std::fs::read_dir(&out)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && segment_matches(pattern, &e.file_name().to_string_lossy()))
                .map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.path()))
                .collect()
        })
        .unwrap_or_default();
    matches.sort_by(|a, b| b.0.cmp(&a.0));
    let found = matches.iter().filter_map(|(_, dir)| expand_from(dir.clone(), rest)).find(|full| full.exists());
    if found.is_some() {
        return found;
    }
    match matches.first() {
        Some((_, dir)) => expand_from(dir.clone(), rest),
        None if !pattern.contains('*') => expand_from(out.join(pattern.split('|').next()?), rest),
        None => None,
    }
}

/// The folder the player picked in the program: the suggested one when it has the marker,
/// else the first folder under the search folder (two deep) that does.
fn find_picked(find: &SaveFind, at: &Where) -> Option<PathBuf> {
    let pick = PathBuf::from(fill(&find.pick, at)?);
    let has = |dir: &Path| dir.join(&find.marker).exists();
    if has(&pick) {
        return Some(pick);
    }
    let search = match &find.search {
        Some(s) => PathBuf::from(fill(s, at)?),
        None => pick.parent()?.to_path_buf(),
    };
    fn walk(dir: &Path, depth: usize, has: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                // Hidden folders and apps' own storage (unreadable on Android 11+) are skipped.
                !name.starts_with('.') && name != "Android"
            })
            .map(|e| e.path())
            .collect();
        dirs.sort();
        if let Some(found) = dirs.iter().find(|d| has(d)) {
            return Some(found.clone());
        }
        if depth > 1 {
            return dirs.iter().find_map(|d| walk(d, depth - 1, has));
        }
        None
    }
    if has(&search) {
        return Some(search);
    }
    walk(&search, FIND_DEPTH, &has)
}

/// The emulator's save folder for this platform, or None when the entry has no usable one
/// (or the player hasn't picked the folder in the program yet: see `unpicked`).
pub fn folder(locations: &[SaveLocation], platform: &str, at: &Where) -> Option<Bridge> {
    let loc = reachable(locations, platform, at)?;
    let path = match loc.path.contains("{found}") {
        true => loc.path.replace("{found}", &find_picked(loc.find.as_ref()?, at)?.to_string_lossy()),
        false => loc.path.clone(),
    };
    let path = fill(&path, at)?;
    let dir = expand(&path)?;
    // Named after the layout, or the location as the entry gives it, so every device (and
    // every entry with the same layout) finds the same archive.
    let archive = matches!(loc.matching, SaveMatching::Tree | SaveMatching::GameFolders).then(|| match loc.layout.as_deref().filter(|l| valid_layout(l)) {
        Some(layout) => format!("{layout}.romora-saves.zip"),
        None => {
            let hash = loc.path.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
            format!("port-{hash:016x}.romora-saves.zip")
        }
    });
    Some(Bridge { dir, matching: loc.matching, archive })
}

/// A layout name safe to use in a file name.
fn valid_layout(name: &str) -> bool {
    !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// When the entry's save folder is one the player picks in the program and Romora can't find
/// it yet: the folder to suggest, created so it can be picked (nothing in it is touched).
pub fn unpicked(locations: &[SaveLocation], platform: &str, at: &Where) -> Option<PathBuf> {
    let loc = location(locations, platform, at.system)?;
    let find = loc.find.as_ref()?;
    if find_picked(find, at).is_some() {
        return None;
    }
    let pick = PathBuf::from(fill(&find.pick, at)?);
    let _ = std::fs::create_dir_all(&pick);
    Some(pick)
}

/// How a suggested folder reads for the player: from the storage root, "Storage/PSP".
pub fn pick_label(pick: &Path, shared: Option<&Path>) -> String {
    match shared.and_then(Path::parent).and_then(|storage| pick.strip_prefix(storage).ok()) {
        Some(rel) => format!("Storage/{}", rel.to_string_lossy().replace('\\', "/")),
        None => pick.to_string_lossy().into_owned(),
    }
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
/// "keep newest" sync keeps working. Returns whether it copied. With `keep_in`, a different
/// older copy at `to` is kept first in that save folder's backups: a save is never lost.
fn copy_if_newer(from: &Path, to: &Path, keep_in: Option<&Path>) -> Result<bool, String> {
    let (src, dst) = (modified(from), modified(to));
    if dst.is_some() && src <= dst {
        return Ok(false);
    }
    if let (Some(save_dir), Some(_)) = (keep_in, dst) {
        let (old, new) = (std::fs::read(to).map_err(|e| format!("Could not read {}: {e}", to.display()))?, std::fs::read(from).ok());
        if new.as_deref() != Some(old.as_slice()) {
            crate::saves::back_up_beside(save_dir, &to.file_name().unwrap_or_default().to_string_lossy(), &old)?;
        }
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
pub fn put_in_place(save_dir: &Path, bridge: &Bridge, rom: &Path) -> Result<Unpacked, String> {
    let placed = match (bridge.matching, &bridge.archive) {
        (SaveMatching::Tree | SaveMatching::GameFolders, Some(archive)) => unpack_keeping(save_dir, archive, &bridge.dir)?,
        (matching, _) => {
            let files = match matching {
                SaveMatching::Rom => game_saves(save_dir, rom),
                // The game's own folder only holds this game's saves.
                _ => all_saves(save_dir),
            };
            let mut placed = Unpacked::default();
            for file in files {
                let to = bridge.dir.join(file.file_name().unwrap_or_default());
                match copy_if_newer(&file, &to, Some(save_dir))? {
                    true => placed.written += 1,
                    false => placed.newer_here += usize::from(modified(&to) > modified(&file)),
                }
            }
            placed
        }
    };
    log::info!("saves: {} put in {} ({} kept there as newer)", placed.written, bridge.dir.display(), placed.newer_here);
    Ok(placed)
}

/// Unpacks the game's save archive into the program's folder. What the folder held is
/// packed first and, when the unpack changed anything, kept in the game's backups.
fn unpack_keeping(save_dir: &Path, archive: &str, dir: &Path) -> Result<Unpacked, String> {
    let before = save_dir.join(format!(".{archive}.romora-before"));
    let _ = std::fs::remove_file(&before);
    // A folder too big to pack (an emulator's whole memory stick) is left as is: unpacking
    // only replaces files with newer copies.
    let had = dir.is_dir()
        && super::tree_saves::pack(dir, &before).unwrap_or_else(|e| {
            log::warn!("could not keep a copy of {} before restoring saves: {e}", dir.display());
            false
        });
    let n = super::tree_saves::unpack(&save_dir.join(archive), dir);
    if had {
        if let Ok(done) = &n {
            if done.written > 0 {
                let bytes = std::fs::read(&before).map_err(|e| e.to_string())?;
                crate::saves::back_up_beside(save_dir, archive, &bytes)?;
            }
        }
        let _ = std::fs::remove_file(&before);
    }
    n
}

/// After the game: brings the emulator's saves back to the game's save folder for sync.
/// `since` is when the game started: with `Changed` matching, files written from then on are
/// this game's.
pub fn collect(bridge: &Bridge, save_dir: &Path, rom: &Path, since: SystemTime) -> Result<usize, String> {
    let files = match (bridge.matching, &bridge.archive) {
        (SaveMatching::Tree, Some(archive)) => {
            return super::tree_saves::pack(&bridge.dir, &save_dir.join(archive)).map(usize::from);
        }
        (SaveMatching::GameFolders, Some(archive)) => {
            return super::tree_saves::pack_game_folders(&bridge.dir, &save_dir.join(archive), since).map(usize::from);
        }
        (SaveMatching::Rom, _) => game_saves(&bridge.dir, rom),
        (SaveMatching::Changed | SaveMatching::Tree | SaveMatching::GameFolders, _) => {
            all_saves(&bridge.dir).into_iter().filter(|f| modified(f).is_some_and(|t| t >= since)).collect()
        }
    };
    let mut n = 0;
    for file in files {
        n += usize::from(copy_if_newer(&file, &save_dir.join(file.file_name().unwrap_or_default()), None)?);
    }
    log::info!("saves: {n} brought back from {}", bridge.dir.display());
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
        SaveLocation { platform: platform.into(), path: path.into(), ..Default::default() }
    }

    #[test]
    fn resolves_save_folders() {
        let at = Where { install: Path::new("/emu/snes9x"), program_dir: Path::new("/emu/snes9x/bin"), rom: Path::new("/games/snes/Mario.sfc"), system: "snes", shared: None, provider: None, app_files: None };
        let locs = [loc("windows-x86_64", "{install}/Saves"), loc("*", "{rom_dir}")];
        let dir = |p: &str| Some(Bridge { dir: PathBuf::from(p), matching: SaveMatching::Rom, archive: None });
        assert_eq!(folder(&locs, "windows-x86_64", &at), dir("/emu/snes9x/Saves"));
        assert_eq!(folder(&locs, "linux-x86_64", &at), dir("/games/snes"));
        assert_eq!(folder(&[loc("*", "{program_dir}/NVRAM")], "linux-x86_64", &at), dir("/emu/snes9x/bin/NVRAM"));
        assert_eq!(folder(&[loc("*", "{data_home}/snes9x/saves")], "linux-x86_64", &at), dir("/emu/snes9x/data/snes9x/saves"));
        assert_eq!(folder(&[loc("*", "{data}/x")], "linux-x86_64", &at), None);
        assert_eq!(folder(&[], "linux-x86_64", &at), None);
    }

    #[test]
    fn android_storage_folders_sync_as_a_tree() {
        let at = Where { install: Path::new(""), program_dir: Path::new(""), rom: Path::new("/r/Snap.z64"), system: "n64", shared: Some(Path::new("/storage/emulated/0/Romora")), provider: None, app_files: None };
        let tree = SaveLocation { platform: "android".into(), path: "{storage}/Snap64/saves".into(), matching: SaveMatching::Tree, ..Default::default() };
        let b = folder(&[tree.clone()], "android", &at).unwrap();
        assert_eq!(b.dir, PathBuf::from("/storage/emulated/0/Snap64/saves"));
        let name = b.archive.unwrap();
        assert!(name.starts_with("port-") && name.ends_with(".romora-saves.zip"));
        // Without "All files access" there is no shared folder, so nothing is guessed.
        let none = Where { shared: None, ..at };
        assert_eq!(folder(&[tree], "android", &none), None);
    }

    #[test]
    fn container_app_files_are_known_only_for_container_apps() {
        let own = crate::platform::container::AppFolders {
            files: PathBuf::from("/c/storage/emulated/0/Android/data/com.sky.SkyEmu/files"),
            data: PathBuf::from("/c/data/user/0/com.sky.SkyEmu"),
        };
        let at = Where { install: Path::new(""), program_dir: Path::new(""), rom: Path::new("/r/Golden Sun.gba"), system: "gba", shared: None, provider: None, app_files: Some(&own) };
        let loc = SaveLocation { platform: "android".into(), path: "{app_files}".into(), ..Default::default() };
        let b = folder(std::slice::from_ref(&loc), "android", &at).unwrap();
        assert_eq!((b.dir, b.matching), (own.files.clone(), SaveMatching::Rom));
        let private = SaveLocation { platform: "android".into(), path: "{app_data}/files/saves".into(), ..Default::default() };
        assert_eq!(folder(&[private], "android", &at).unwrap().dir, PathBuf::from("/c/data/user/0/com.sky.SkyEmu/files/saves"));
        // An app installed in Android itself: its own folder is locked, so nothing is guessed.
        assert_eq!(folder(std::slice::from_ref(&loc), "android", &Where { app_files: None, ..at }), None);
        // Beside a location for the app installed in Android, the container's own folder wins
        // in the container, and the other one is used outside it.
        let picked = SaveLocation { platform: "android".into(), path: "{storage}/Emu".into(), ..Default::default() };
        let both = [picked.clone(), loc.clone()];
        assert_eq!(reachable(&both, "android", &at).map(|l| l.path.as_str()), Some("{app_files}"));
        assert_eq!(reachable(&both, "android", &Where { app_files: None, ..at }).map(|l| l.path.as_str()), Some("{storage}/Emu"));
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
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
        assert_eq!(std::fs::read(emu.join("Pokemon.sav")).unwrap(), b"synced");
        // Same time on both sides: nothing to do.
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 0);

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
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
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

    #[test]
    fn finds_the_folder_the_player_picked() {
        let storage = tmp("storage");
        let shared = storage.join("Romora");
        std::fs::create_dir_all(&shared).unwrap();
        let at = Where { install: Path::new(""), program_dir: Path::new(""), rom: Path::new("/r/Game.iso"), system: "psp", shared: Some(&shared), provider: None, app_files: None };
        let psp = SaveLocation {
            platform: "android".into(),
            path: "{found}/SAVEDATA".into(),
            matching: SaveMatching::GameFolders,
            layout: Some("psp-savedata".into()),
            find: Some(SaveFind { marker: "SYSTEM/ppsspp.ini".into(), pick: "{storage}/PSP".into(), search: Some("{storage}".into()) }),
            ..Default::default()
        };
        let locs = [psp];
        // Not picked yet: no folder, and the suggested one is made so it can be picked.
        assert_eq!(folder(&locs, "android", &at), None);
        assert_eq!(unpicked(&locs, "android", &at), Some(storage.join("PSP")));
        assert!(storage.join("PSP").is_dir());
        assert_eq!(pick_label(&storage.join("PSP"), Some(&shared)), "Storage/PSP");
        // The player picked another folder, two deep: it is found by its marker.
        std::fs::create_dir_all(storage.join("Games/PSP/SYSTEM")).unwrap();
        std::fs::write(storage.join("Games/PSP/SYSTEM/ppsspp.ini"), b"").unwrap();
        let b = folder(&locs, "android", &at).unwrap();
        assert_eq!(b.dir, storage.join("Games/PSP/SAVEDATA"));
        assert_eq!(b.archive.as_deref(), Some("psp-savedata.romora-saves.zip"));
        assert_eq!(unpicked(&locs, "android", &at), None);
        std::fs::remove_dir_all(storage).ok();
    }

    #[test]
    fn console_locations_and_wildcard_folders() {
        let root = tmp("wild");
        std::fs::create_dir_all(root.join("sdmc/Nintendo 3DS/abc123/def456/title/00040000")).unwrap();
        let general = loc("*", "{rom_dir}");
        let three_ds = SaveLocation { systems: vec!["3ds".into()], path: format!("{}/sdmc/Nintendo 3DS/*/*/title/00040000", root.display()), matching: SaveMatching::GameFolders, ..loc("*", "") };
        let locs = [general, three_ds];
        let at = |system| Where { install: Path::new(""), program_dir: Path::new(""), rom: Path::new("/games/x/Game.bin"), system, shared: None, provider: None, app_files: None };
        assert_eq!(folder(&locs, "linux-x86_64", &at("3ds")).unwrap().dir, root.join("sdmc/Nintendo 3DS/abc123/def456/title/00040000"));
        assert_eq!(folder(&locs, "linux-x86_64", &at("nds")).unwrap().dir, PathBuf::from("/games/x"));
        assert!(wildcard("ULUS*", "ulus10041DATA") && !wildcard("ULUS*", "NPJH5") && wildcard("a*c", "abc"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn name_lists_pick_the_folder_that_has_the_saves() {
        let root = tmp("alternatives");
        let data = root.join("Dusklight");
        for d in ["mods", "texture_replacements"] {
            std::fs::create_dir_all(data.join(d)).unwrap();
        }
        let path = format!("{}/USA|EUR|JAP/Card A", data.display());
        // No region folder yet: the first name stands in, never another folder.
        assert_eq!(expand(&path), Some(data.join("USA/Card A")));
        // The player's European copy made its card: that one.
        std::fs::create_dir_all(data.join("EUR/Card A")).unwrap();
        std::fs::create_dir_all(data.join("JAP")).unwrap();
        assert_eq!(expand(&path), Some(data.join("EUR/Card A")));
        // `*` still needs a folder to match.
        assert_eq!(expand(&format!("{}/x*/Card A", data.display())), None);
        std::fs::remove_dir_all(root).ok();
    }


    #[test]
    fn restoring_keeps_the_programs_older_copy() {
        let saves = tmp("keep-saves");
        let emu = tmp("keep-emu");
        let rom = Path::new("/games/gba/Pokemon.gba");
        std::fs::write(emu.join("Pokemon.sav"), b"device").unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(emu.join("Pokemon.sav")).unwrap().set_modified(old).unwrap();
        std::fs::write(saves.join("Pokemon.sav"), b"synced").unwrap();
        let bridge = Bridge { dir: emu.clone(), matching: SaveMatching::Rom, archive: None };
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
        assert_eq!(std::fs::read(emu.join("Pokemon.sav")).unwrap(), b"synced");
        let kept: Vec<_> = std::fs::read_dir(saves.join(crate::saves::LOCAL_BACKUPS).join("Pokemon.sav")).unwrap().flatten().collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read(kept[0].path()).unwrap(), b"device");
        std::fs::remove_dir_all(saves).ok();
        std::fs::remove_dir_all(emu).ok();
    }

}
