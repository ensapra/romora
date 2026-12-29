//! Moves save files between where an emulator writes them and the game's Romora save
//! folder, which save sync keeps in step with RomM. Catalog entries say where their saves
//! live with `[[saves]]`; entries without one are expected to write to `{saves}` directly.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::wildcard::wildcard;
use std::time::SystemTime;

use crate::catalog::{SaveFind, SaveLocation, SaveMatching};
use crate::left_saves::{self, Left};
use crate::save_files::{self, ARCHIVE};

use super::unplaced;

/// Extensions of in-game save files (battery saves, memory cards). Save states are left
/// out on purpose: they belong to one emulator version.
pub(super) const SAVE_EXTENSIONS: &[&str] = &["sav", "srm", "eep", "fla", "sra", "mpk", "dsv", "mcd", "mcr", "rtc", "nv", "ram", "eeprom", "flash"];

/// Folder values for `[[saves]]` paths.
#[derive(Clone, Copy)]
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
    /// Android: the app's own folders, for `{app_files}` and `{app_data}`; known only where
    /// Romora can read them (its copy of a patched app's, see `app_folders`).
    pub app_files: Option<&'a AppFolders>,
}

/// Where the folders an Android app keeps to itself can be read.
#[derive(Debug, Clone)]
pub struct AppFolders {
    /// `Android/data/<package>/files` (`{app_files}`).
    pub files: PathBuf,
    /// `/data/data/<package>`, the app's private folder (`{app_data}`).
    pub data: PathBuf,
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

/// The save location for this platform and console, among those in the app's own folders
/// (`own`) or among the others. On Android only locations Romora can reach count: shared
/// storage, or the app's shared folder (`{provider}`).
pub fn pick<'l>(locations: &'l [SaveLocation], platform: &str, system: &str, own: bool) -> Option<&'l SaveLocation> {
    let usable = |l: &SaveLocation| match own {
        true => l.in_app_files(),
        false => !l.in_app_files() && (platform != "android" || l.in_shared_storage() || l.provider.is_some()),
    };
    crate::catalog::platform_ids(platform)
        .chain(["*"])
        .find_map(|p| locations.iter().filter(|l| l.platform == p && l.covers(system) && usable(l)).min_by_key(|l| l.systems.is_empty()))
}

/// The save location to use here: the app's own folders win where Romora can read them;
/// elsewhere they are locked, so such locations are left out.
fn reachable<'l>(locations: &'l [SaveLocation], platform: &str, at: &Where) -> Option<&'l SaveLocation> {
    at.app_files.and_then(|_| pick(locations, platform, at.system, true)).or_else(|| pick(locations, platform, at.system, false))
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
        true => path.replace("{disc_region}", crate::nintendo_disc::region(at.rom).unwrap_or("USA|EUR|JAP")),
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
///
/// The first of [`folders`].
pub fn folder(locations: &[SaveLocation], platform: &str, at: &Where) -> Option<Bridge> {
    folders(locations, platform, at).into_iter().next()
}

/// Every folder the emulator may keep this game's saves in, the likeliest first. Mostly one: an
/// app that lets the player choose (PPSSPP) uses the folder they picked once there is one. What
/// it kept in its own folder before that may still be there, and a picked folder can also be left
/// from an earlier install that this one doesn't use, so its own counts too when it holds
/// anything: the save goes into both, and progress comes back from whichever has it.
pub fn folders(locations: &[SaveLocation], platform: &str, at: &Where) -> Vec<Bridge> {
    let Some(loc) = reachable(locations, platform, at) else { return Vec::new() };
    let own = resolve(loc, at);
    let picked = at.app_files.and_then(|_| pick(locations, platform, at.system, false)).filter(|l| l.find.is_some()).and_then(|l| resolve(l, at));
    let own = own.filter(|b| picked.is_none() || crate::library::dir_size(&b.dir) > 0);
    picked.into_iter().chain(own).collect()
}

/// The folder a location stands for on this device.
fn resolve(loc: &SaveLocation, at: &Where) -> Option<Bridge> {
    let path = match loc.path.contains("{found}") {
        true => loc.path.replace("{found}", &find_picked(loc.find.as_ref()?, at)?.to_string_lossy()),
        false => loc.path.clone(),
    };
    let path = fill(&path, at)?;
    let dir = expand(&path).or_else(|| before_first_run(loc, &path, at))?;
    // Named after the layout, or the location as the entry gives it, so every device (and
    // every entry with the same layout) finds the same archive.
    Some(Bridge { dir, matching: loc.matching, archive: archive_name(loc) })
}

/// The save folder of a program that hasn't made it yet, when its name is known beforehand.
fn before_first_run(loc: &SaveLocation, path: &str, at: &Where) -> Option<PathBuf> {
    let mut names = match &loc.users {
        Some(users) => vec![super::switch_users::first(Path::new(&fill(users, at)?))?],
        None => loc.first.clone(),
    }
    .into_iter();
    Path::new(path).components().map(|c| c.as_os_str().to_string_lossy().into_owned()).map(|part| if part == "*" { names.next() } else { (!is_pattern(&part)).then_some(part) }).collect()
}

/// Before a game's save goes in: makes the user an emulator would make on its first start, so
/// its save folder is known and the save is there from that start on.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub fn prepare_first_run(locations: &[SaveLocation], platform: &str, at: &Where) -> Result<(), String> {
    let Some(loc) = reachable(locations, platform, at) else { return Ok(()) };
    let Some(users) = loc.users.as_deref().and_then(|u| fill(u, at)) else { return Ok(()) };
    let there = fill(&loc.path, at).and_then(|path| expand(&path)).and_then(|dir| Some(dir.file_name()?.to_string_lossy().into_owned()));
    super::switch_users::make(Path::new(&users), there.as_deref())
}

/// The archive a location's saves travel in, when they are more than single files.
pub fn archive_name(loc: &SaveLocation) -> Option<String> {
    matches!(loc.matching, SaveMatching::Tree | SaveMatching::GameFolders).then(|| match loc.layout.as_deref().filter(|l| valid_layout(l)) {
        Some(layout) => format!("{layout}{ARCHIVE}"),
        None => {
            let hash = loc.path.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
            format!("port-{hash:016x}{ARCHIVE}")
        }
    })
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
    name.starts_with('.') || name.ends_with(".romora-tmp") || name.ends_with(".tmp") || name.ends_with(".bak") || name.ends_with(".zip")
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

/// What Romora last put in, or brought back from, each program's folder: path -> SHA-256 of
/// the save. While the game's save is still that one, a different file in the program's folder
/// is progress made since; once it changed (synced, imported, restored), it goes in.
const PLACED: &str = ".romora-placed.json";

type Placed = BTreeMap<String, String>;

fn placed(save_dir: &Path) -> Placed {
    std::fs::read(save_dir.join(PLACED)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn note_placed(save_dir: &Path, placed: &Placed) -> Result<(), String> {
    save_files::write(&save_dir.join(PLACED), &serde_json::to_vec(placed).map_err(|e| e.to_string())?)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Forgets what Romora put in the app folder `dir` when the app was installed anew since
/// (`installed`: when Android first installed the copy there is now): uninstalling emptied it.
/// Without this, a save the new copy starts by itself would pass for progress on the old one.
pub fn forget_if_reinstalled(save_dir: &Path, dir: &Path, installed: i64) -> Result<(), String> {
    let mut known = placed(save_dir);
    let mark = format!("{} installed", key(dir));
    let noted = known.get(&mark).and_then(|at| at.parse::<i64>().ok());
    // An older Romora didn't note it: then what it noted last says whether that was before.
    let noted_before = || modified(&save_dir.join(PLACED)).and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).is_some_and(|t| (t.as_millis() as i64) < installed);
    if noted == Some(installed) {
        return Ok(());
    }
    if noted.is_some() || noted_before() {
        known.retain(|path, _| !Path::new(path).starts_with(dir));
    }
    known.insert(mark, installed.to_string());
    note_placed(save_dir, &known)
}

/// This game's save files in the program's folder, by name, as far as they can be told from
/// other games': `left` knows the names and folders it had in the playthroughs it left.
fn own_files(bridge: &Bridge, rom: &Path, left: &Left) -> Result<BTreeMap<String, PathBuf>, String> {
    if let Some(archive) = &bridge.archive {
        return match bridge.matching {
            SaveMatching::GameFolders => super::tree_saves::files_in(&bridge.dir, |folder| left.had_folder(archive, folder)),
            _ => super::tree_saves::files(&bridge.dir),
        };
    }
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let files = match bridge.matching {
        SaveMatching::Rom => game_saves(&bridge.dir, rom),
        _ => all_saves(&bridge.dir).into_iter().filter(|p| left.had_file(&name(p))).collect(),
    };
    Ok(files.into_iter().map(|p| (name(&p), p)).collect())
}

/// The note of an earlier switch while the program's folder still holds the save of a
/// playthrough the game left (see `left_saves`).
fn left_behind(save_dir: &Path, bridge: &Bridge, rom: &Path) -> Result<Option<Left>, String> {
    // A program that saves straight into Romora's save folder has nothing of its own.
    if bridge.dir == save_dir {
        return Ok(None);
    }
    let Some(left) = Left::at(save_dir, &key(&bridge.dir))? else { return Ok(None) };
    Ok((!left.made_since(&own_files(bridge, rom, &left)?)).then_some(left))
}

/// What [`put_in_place`] did to the program's folder.
#[derive(Debug, Default)]
pub struct Put {
    /// Save files written there.
    pub written: usize,
    /// Files (then emptied folders) of a playthrough the game left, gone from there.
    pub removed: Vec<PathBuf>,
    /// Files with a name this game used, but holding something Romora never saw it save: maybe
    /// another game's on a shared memory card. They stay.
    pub unsure: Vec<String>,
    /// The program had a save there that Romora had never seen: it is only in the backups now.
    pub aside: bool,
}

impl Put {
    /// What the player has to know before the game starts.
    pub fn note(&self, program: &str) -> Option<String> {
        let unsure = (!self.unsure.is_empty()).then(|| format!("{program} still has {} from before you changed playthrough. Romora left it there because other games may use it too.", self.unsure.join(", ")));
        let aside = self.aside.then(|| format!("{program} had a save Romora hadn't seen. It is in the game's backups; you play on with the one in Romora."));
        let notes: Vec<String> = unsure.into_iter().chain(aside).collect();
        (!notes.is_empty()).then(|| notes.join("\n"))
    }
}

/// Before launch: puts the game's current save where the emulator reads it. A different copy
/// there goes to the game's backups, and so does the save of a playthrough the game left.
#[cfg(not(target_os = "android"))]
pub fn put_in_place(save_dir: &Path, bridge: &Bridge, rom: &Path) -> Result<Put, String> {
    put_through(save_dir, bridge, rom, |_| Ok(()))
}

/// [`put_in_place`] for a copy of the program's folder: `push` carries the changes into the
/// program itself. Only once it did does Romora count them as done.
pub fn put_through(save_dir: &Path, bridge: &Bridge, rom: &Path, push: impl FnOnce(&Put) -> Result<(), String>) -> Result<Put, String> {
    let mut known = placed(save_dir);
    let mut put = Put::default();
    if let Some(left) = left_behind(save_dir, bridge, rom)? {
        let mut own = own_files(bridge, rom, &left)?;
        if bridge.matching == SaveMatching::Changed {
            // Memory cards can be shared by every game: only one that is still what this game
            // last saved is surely its own.
            own.retain(|name, path| {
                let ours = read(path).is_ok_and(|b| known.get(&key(path)) == Some(&save_files::sha256(&b)));
                if !ours { put.unsure.push(name.clone()); }
                ours
            });
        }
        put.removed = left_saves::move_to_backups(save_dir, bridge.archive.as_deref(), &own, &[&bridge.dir])?;
        known.retain(|path, _| !Path::new(path).starts_with(&bridge.dir));
    }
    let mut n = 0;
    if let Some(archive) = &bridge.archive {
        let from = save_dir.join(archive);
        if from.exists() {
            let hash = save_files::sha256(&read(&from)?);
            let unchanged = known.get(&key(&bridge.dir)) == Some(&hash);
            let unseen = !unchanged && holds_unseen(bridge, &from, known.get(&key(&bridge.dir)), &hash);
            n = keeping(save_dir, archive, &bridge.dir, !unchanged, || super::tree_saves::unpack(&from, &bridge.dir, unchanged))?;
            put.aside |= unseen && n > 0;
            known.insert(key(&bridge.dir), hash);
        }
        // Saves that came under their own name, raw or zipped, go over it. A folder shared by
        // every game can't tell whose a loose file is.
        let folders = bridge.matching == SaveMatching::GameFolders;
        let files = save_files::arrived(&from, !folders)?;
        if !files.is_empty() {
            let started = SystemTime::now() - std::time::Duration::from_secs(2);
            let contents = save_files::Contents { files, packed: false };
            n += keeping(save_dir, archive, &bridge.dir, true, || super::tree_saves::put(contents, &bridge.dir, false))?;
            if folders {
                super::tree_saves::pack_game_folders(&bridge.dir, &from, started)?;
            } else {
                super::tree_saves::pack(&bridge.dir, &from)?;
            }
            if from.exists() {
                known.insert(key(&bridge.dir), save_files::sha256(&read(&from)?));
            }
            save_files::took(save_dir)?;
        }
    } else {
        let files = match bridge.matching {
            SaveMatching::Rom => game_saves(save_dir, rom),
            // The game's own folder only holds this game's saves.
            _ => all_saves(save_dir),
        };
        for file in files {
            let name = file.file_name().unwrap_or_default();
            let to = bridge.dir.join(name);
            let bytes = read(&file)?;
            let hash = save_files::sha256(&bytes);
            if to.exists() {
                let there = read(&to)?;
                if there != bytes {
                    if known.get(&key(&to)) == Some(&hash) {
                        continue;
                    }
                    crate::saves::back_up_beside(save_dir, &name.to_string_lossy(), &there)?;
                    put.aside |= known.get(&key(&to)) != Some(&save_files::sha256(&there));
                }
            }
            n += save_files::place(vec![(to.clone(), bytes)], false)?;
            known.insert(key(&to), hash);
        }
    }
    put.written = n;
    // One the save in use has too was replaced just now.
    put.unsure.retain(|name| !save_dir.join(name).exists());
    push(&put)?;
    if !known.is_empty() {
        note_placed(save_dir, &known)?;
    }
    left_saves::made_right(save_dir, &key(&bridge.dir))?;
    log::info!("saves: {n} put in {}, {} of another playthrough moved to backups", bridge.dir.display(), put.removed.len());
    Ok(put)
}

/// Whether the program's folder holds saves of the game in `archive` that are neither what Romora
/// last put there or brought back (`known`) nor what is about to go in (`new`).
fn holds_unseen(bridge: &Bridge, archive: &Path, known: Option<&String>, new: &str) -> bool {
    let files = match bridge.matching {
        SaveMatching::GameFolders => super::tree_saves::game_folders(&bridge.dir, &save_files::top_folders(archive), &|_| false),
        _ => super::tree_saves::files(&bridge.dir),
    };
    let packed = archive.with_file_name(format!(".{}.romora-seen", archive.file_name().unwrap_or_default().to_string_lossy()));
    let _ = std::fs::remove_file(&packed);
    let has = files.and_then(|files| Ok(save_files::pack(&files, &packed)?.then_some(save_files::sha256(&read(&packed)?))));
    let _ = std::fs::remove_file(&packed);
    match has {
        Ok(has) => has.is_some_and(|has| Some(&has) != known && has != new),
        Err(e) => {
            log::warn!("could not tell what {} holds: {e}", bridge.dir.display());
            false
        }
    }
}

/// Changes the program's folder with `change`. With `keep`, what the folder held is packed
/// first and, when anything changed, kept in the game's backups.
fn keeping(save_dir: &Path, archive: &str, dir: &Path, keep: bool, change: impl FnOnce() -> Result<usize, String>) -> Result<usize, String> {
    let before = save_dir.join(format!(".{archive}.romora-before"));
    let _ = std::fs::remove_file(&before);
    // A folder too big to pack (an emulator's whole memory stick) can't be kept as a whole.
    let had = keep
        && dir.is_dir()
        && super::tree_saves::pack(dir, &before).unwrap_or_else(|e| {
            log::warn!("could not keep a copy of {} before restoring saves: {e}", dir.display());
            false
        });
    let n = change();
    if had {
        if matches!(n, Ok(written) if written > 0) {
            crate::saves::back_up_beside(save_dir, archive, &read(&before)?)?;
        }
        let _ = std::fs::remove_file(&before);
    }
    n
}

/// Whether the game saved in this folder: it has a file `wrote` says is changed that isn't just
/// what Romora put there before the game started.
pub fn played_in(bridge: &Bridge, save_dir: &Path, rom: &Path, wrote: &dyn Fn(SystemTime) -> bool) -> Result<bool, String> {
    let recent = |path: &Path| modified(path).is_some_and(wrote);
    if let Some(archive) = &bridge.archive {
        let files = match bridge.matching {
            SaveMatching::GameFolders => super::tree_saves::game_folders(&bridge.dir, &Default::default(), wrote)?,
            _ => super::tree_saves::files(&bridge.dir)?,
        };
        let held: BTreeMap<String, Vec<u8>> = save_files::read(&save_dir.join(archive)).map(|held| held.files.into_iter().collect()).unwrap_or_default();
        return Ok(files.iter().any(|(name, path)| recent(path) && !std::fs::read(path).is_ok_and(|bytes| held.get(name) == Some(&bytes))));
    }
    let known = placed(save_dir);
    let files = match bridge.matching {
        SaveMatching::Rom => game_saves(&bridge.dir, rom),
        _ => all_saves(&bridge.dir),
    };
    Ok(files.iter().any(|path| recent(path) && !std::fs::read(path).is_ok_and(|bytes| known.get(&key(path)) == Some(&save_files::sha256(&bytes)))))
}

/// Whether Romora ever put this game's save in a program, or brought one back.
pub fn has_noted(save_dir: &Path) -> bool {
    save_dir.join(PLACED).is_file()
}

/// A game's own save files in a program's folder.
#[derive(Debug, Default)]
pub struct Own {
    /// By name in that folder.
    pub files: Vec<String>,
    /// When the game last saved there without Romora: a file changed after Romora last put it
    /// there or brought it back.
    pub saved: Option<SystemTime>,
}

/// This game's save files in the program's folder, and whether it saved there without Romora.
/// Goes by file times only, so it is quick; bringing them back compares what they hold. Only
/// files Romora can tell are the game's: not a new folder among other games'
/// ([`SaveMatching::GameFolders`]), nor a new memory card ([`SaveMatching::Changed`]).
pub fn own_saves(bridge: &Bridge, save_dir: &Path, rom: &Path) -> Result<Own, String> {
    // Never played through Romora: there is nothing to compare with.
    let Some(noted) = modified(&save_dir.join(PLACED)) else { return Ok(Own::default()) };
    let files: Vec<PathBuf> = match (&bridge.archive, bridge.matching) {
        (Some(archive), SaveMatching::GameFolders) => super::tree_saves::game_folders(&bridge.dir, &save_files::top_folders(&save_dir.join(archive)), &|_| false)?.into_values().collect(),
        (Some(_), _) => super::tree_saves::files(&bridge.dir)?.into_values().collect(),
        (None, SaveMatching::Rom) => game_saves(&bridge.dir, rom),
        (None, _) => {
            let known = placed(save_dir);
            all_saves(&bridge.dir).into_iter().filter(|p| known.contains_key(&key(p))).collect()
        }
    };
    let saved = match left_behind(save_dir, bridge, rom)? {
        Some(_) => None,
        None => files.iter().filter_map(|p| modified(p)).filter(|t| *t > noted).max(),
    };
    Ok(Own { files: files.iter().map(|p| key(p.strip_prefix(&bridge.dir).unwrap_or(p))).collect(), saved })
}

/// [`collect_from`] where nobody has to be asked: `save_dir` only gathers what the program has.
pub fn collect(bridge: &Bridge, save_dir: &Path, rom: &Path, since: SystemTime) -> Result<usize, String> {
    collect_from(bridge, save_dir, rom, &|t| t >= since, &|_, _| Ok(true))
}

/// After the game: brings the emulator's saves back to the game's save folder for sync.
/// `wrote` tells whether a file changed at that time is this game's, where several games share
/// a folder. A save in the save folder that isn't the one this program had is only replaced
/// when `asks` allows it (see [`unplaced`]).
pub fn collect_from(bridge: &Bridge, save_dir: &Path, rom: &Path, wrote: &dyn Fn(SystemTime) -> bool, asks: unplaced::Asks) -> Result<usize, String> {
    if left_behind(save_dir, bridge, rom)?.is_some() {
        log::info!("saves: {} holds another playthrough's save; nothing brought back", bridge.dir.display());
        return Ok(0);
    }
    let mut known = placed(save_dir);
    let mut n = 0;
    if let Some(archive) = &bridge.archive {
        let to = save_dir.join(archive);
        let files = match bridge.matching {
            SaveMatching::GameFolders => super::tree_saves::game_folders(&bridge.dir, &save_files::top_folders(&to), wrote)?,
            _ => super::tree_saves::files(&bridge.dir)?,
        };
        let had = known.get(&key(&bridge.dir)).cloned();
        let held = if to.exists() { Some(save_files::sha256(&read(&to)?)) } else { None };
        if held.is_none() || held == had {
            if !files.is_empty() { save_files::before_first_archive(&to)?; }
            n += usize::from(save_files::pack(&files, &to)?);
            if n > 0 {
                known.insert(key(&bridge.dir), save_files::sha256(&read(&to)?));
            }
        } else {
            let packed = save_dir.join(format!(".{archive}.romora-new"));
            let _ = std::fs::remove_file(&packed);
            if save_files::pack(&files, &packed)? {
                let bytes = read(&packed)?;
                let hash = Some(save_files::sha256(&bytes));
                // Still what this program had before the other save came: it has nothing new.
                let nothing_new = hash == had;
                if hash != held && !nothing_new && unplaced::settle(save_dir, archive, &bytes, asks)? {
                    std::fs::rename(&packed, &to).map_err(|e| format!("Could not store the saves: {e}"))?;
                    known.insert(key(&bridge.dir), save_files::sha256(&bytes));
                    n += 1;
                } else if let Some(hash) = hash.clone().filter(|_| hash == held) {
                    known.insert(key(&bridge.dir), hash);
                }
                let _ = std::fs::remove_file(&packed);
            }
        }
    } else {
        let files = match bridge.matching {
            SaveMatching::Rom => game_saves(&bridge.dir, rom),
            _ => all_saves(&bridge.dir).into_iter().filter(|f| modified(f).is_some_and(wrote)).collect(),
        };
        for file in files {
            let to = save_dir.join(file.file_name().unwrap_or_default());
            let bytes = read(&file)?;
            let hash = save_files::sha256(&bytes);
            // Still what Romora put there: nothing was saved, and the game's save may have
            // moved on since.
            if to.exists() && known.get(&key(&file)) == Some(&hash) {
                continue;
            }
            let held = if to.exists() { Some(read(&to)?) } else { None };
            if held.as_ref() != Some(&bytes) {
                let progress = held.is_none_or(|held| known.get(&key(&file)) == Some(&save_files::sha256(&held)));
                if !progress && !unplaced::settle(save_dir, &file.file_name().unwrap_or_default().to_string_lossy(), &bytes, asks)? {
                    continue;
                }
                save_files::write(&to, &bytes)?;
                // The save list shows when the player saved.
                if let Some(t) = modified(&file) {
                    let _ = std::fs::File::options().write(true).open(&to).and_then(|f| f.set_modified(t));
                }
                n += 1;
            }
            known.insert(key(&file), hash);
        }
    }
    if !known.is_empty() {
        note_placed(save_dir, &known)?;
    }
    left_saves::made_right(save_dir, &key(&bridge.dir))?;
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

    #[test]
    fn a_save_the_program_made_unseen_is_told_about_when_another_goes_in() {
        for archive in [None, Some("t.romora-saves.zip".to_string())] {
            let (dir, saves) = (tmp("unseen-emu"), tmp("unseen-game"));
            let rom = dir.join("Game.gba");
            let matching = if archive.is_some() { SaveMatching::Tree } else { SaveMatching::Rom };
            let b = Bridge { dir: dir.clone(), matching, archive: archive.clone() };
            // Another device's save arrives.
            let arrive = |bytes: &[u8]| {
                let from = tmp("unseen-other");
                std::fs::write(from.join("Game.sav"), bytes).unwrap();
                match &archive {
                    Some(a) => super::super::tree_saves::pack(&from, &saves.join(a)).map(|_| ()).unwrap(),
                    None => std::fs::write(saves.join("Game.sav"), bytes).unwrap(),
                }
            };
            arrive(b"one");
            assert!(put_in_place(&saves, &b, &rom).unwrap().note("mGBA").is_none(), "nothing there yet");
            arrive(b"two");
            assert!(put_in_place(&saves, &b, &rom).unwrap().note("mGBA").is_none(), "only what Romora put there");
            std::fs::write(dir.join("Game.sav"), b"never collected").unwrap();
            arrive(b"three");
            assert!(put_in_place(&saves, &b, &rom).unwrap().note("mGBA").unwrap().contains("backups"));
            assert_eq!(std::fs::read(dir.join("Game.sav")).unwrap(), b"three");
        }
    }

    fn loc(platform: &str, path: &str) -> SaveLocation {
        SaveLocation { platform: platform.into(), path: path.into(), ..Default::default() }
    }

    /// The shipped entry of an emulator, in a new folder on a computer where it never ran.
    fn never_ran(id: &str, game: &str, zip: &[(&str, &[u8])]) -> (PathBuf, PathBuf) {
        let entries: Vec<crate::catalog::Manifest> = serde_json::from_str(include_str!("../../../addons/romora/entries.json")).unwrap();
        let m = entries.into_iter().find(|m| m.id == id).unwrap();
        let (emu, saves) = (tmp(&format!("first-{id}")), tmp(&format!("first-{id}-saves")));
        std::fs::write(saves.join("anything at all.zip"), save_files::wrap(zip)).unwrap();
        let rom = PathBuf::from("/games/Game.nsp");
        let at = Where { install: &emu, program_dir: &emu, rom: &rom, system: game, shared: None, provider: None, app_files: None };
        prepare_first_run(&m.saves, "windows-x86_64", &at).unwrap();
        let bridge = folder(&m.saves, "windows-x86_64", &at).unwrap_or_else(|| panic!("{id}: no folder before its first start"));
        put_in_place(&saves, &bridge, &rom).unwrap();
        // It is still the same folder once the program has run.
        assert_eq!(folder(&m.saves, "windows-x86_64", &at).unwrap().dir, bridge.dir, "{id}");
        assert!(saves.join(bridge.archive.unwrap()).exists(), "{id}: the save is Romora's from now on");
        (emu, bridge.dir)
    }

    #[test]
    fn a_save_is_there_at_an_emulators_very_first_start() {
        for (id, system) in [("eden", "switch"), ("eglantine", "switch-2"), ("lichii", "switch-2"), ("lichii", "switch")] {
            // Zipped on another device, so below another user's id.
            let (emu, dir) = never_ran(id, system, &[("save/0000000000000000/AAAABBBBCCCCDDDDEEEEFFFF00001111/01007EF00011E000/slot/a.sav", b"mine")]);
            assert_eq!(std::fs::read(dir.join("01007EF00011E000/slot/a.sav")).unwrap(), b"mine", "{id}");
            // The user it was put under is the one the emulator will start with.
            let user = super::super::switch_users::first(&emu.join("user/nand/system/save/8000000000000010/su/avators/profiles.dat")).unwrap();
            assert_eq!(dir.file_name().unwrap().to_string_lossy(), user);
        }
        let (emu, _) = never_ran("azahar", "3ds", &[("title/00040000/00033500/data/00000001/save00.bin", b"mine")]);
        let zeros = "0".repeat(32);
        let file = emu.join(format!("user/sdmc/Nintendo 3DS/{zeros}/{zeros}/title/00040000/00033500/data/00000001/save00.bin"));
        assert_eq!(std::fs::read(file).unwrap(), b"mine");
    }

    #[test]
    fn the_user_an_emulator_has_is_the_one_used() {
        let emu = tmp("own-user");
        let mine = emu.join("user/nand/user/save/0000000000000000/0123456789ABCDEF0123456789ABCDEF");
        std::fs::create_dir_all(&mine).unwrap();
        let l = SaveLocation { users: Some("{program_dir}/profiles.dat".into()), ..loc("*", "{program_dir}/user/nand/user/save/0000000000000000/*") };
        let at = Where { install: &emu, program_dir: &emu, rom: Path::new("/g.nsp"), system: "switch", shared: None, provider: None, app_files: None };
        assert_eq!(folder(&[l], "linux-x86_64", &at).unwrap().dir, mine);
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
    fn an_apps_own_folders_are_used_only_where_romora_reads_them() {
        let own = AppFolders { files: PathBuf::from("/copy/files"), data: PathBuf::from("/copy/data") };
        let at = Where { install: Path::new(""), program_dir: Path::new(""), rom: Path::new("/r/Golden Sun.gba"), system: "gba", shared: Some(Path::new("/s/Romora")), provider: None, app_files: Some(&own) };
        let locked = Where { app_files: None, ..at };
        let files = loc("android", "{app_files}/saves");
        let dir = |locs: &[SaveLocation], at: &Where| folder(locs, "android", at).map(|b| b.dir);
        assert_eq!(dir(&[files.clone()], &at), Some("/copy/files/saves".into()));
        assert_eq!(dir(&[loc("android", "{app_data}/files/saves")], &at), Some("/copy/data/files/saves".into()));
        // An app from elsewhere: its own folder is locked, so nothing is guessed.
        assert_eq!(dir(&[files.clone()], &locked), None);
        // Beside a shared location, its own folder wins where it can be read.
        let both = [loc("android", "{storage}/Emu"), files.clone()];
        assert_eq!(dir(&both, &at), Some("/copy/files/saves".into()));
        assert_eq!(dir(&both, &locked), Some("/s/Emu".into()));
        // A location for the game's console wins over the general one.
        let psp = SaveLocation { systems: vec!["psp".into()], ..loc("android", "{app_data}/psp") };
        assert_eq!(dir(&[files.clone(), psp.clone()], &Where { system: "psp", ..at }), Some("/copy/data/psp".into()));
        assert_eq!(dir(&[files, psp], &at), Some("/copy/files/saves".into()));
    }

    #[test]
    fn a_folder_picked_in_the_app_is_used_and_its_own_never_forgotten() {
        let root = tmp("own-or-picked");
        let (storage, own) = (root.join("storage"), AppFolders { files: root.join("own/files"), data: root.join("own/data") });
        let shared = storage.join("Romora");
        let at = Where { install: Path::new(""), program_dir: Path::new(""), rom: Path::new("/r/Game.iso"), system: "psp", shared: Some(&shared), provider: None, app_files: Some(&own) };
        let picked = SaveLocation { find: Some(SaveFind { marker: "SYSTEM/ppsspp.ini".into(), pick: "{storage}/PSP".into(), search: None }), ..loc("android", "{found}/SAVEDATA") };
        let locs = [picked, loc("android", "{app_files}/PSP/SAVEDATA")];
        let dirs = || folders(&locs, "android", &at).into_iter().map(|b| b.dir).collect::<Vec<_>>();
        std::fs::create_dir_all(own.files.join("PSP/SAVEDATA")).unwrap();
        assert_eq!(dirs(), [own.files.join("PSP/SAVEDATA")], "no folder picked");
        std::fs::create_dir_all(storage.join("PSP/SYSTEM")).unwrap();
        std::fs::write(storage.join("PSP/SYSTEM/ppsspp.ini"), b"").unwrap();
        assert_eq!(dirs(), [storage.join("PSP/SAVEDATA")]);
        std::fs::create_dir_all(own.files.join("PSP/SAVEDATA/ULUS1")).unwrap();
        std::fs::write(own.files.join("PSP/SAVEDATA/ULUS1/DATA.BIN"), b"save").unwrap();
        assert_eq!(dirs(), [storage.join("PSP/SAVEDATA"), own.files.join("PSP/SAVEDATA")], "saved there before the player picked");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn progress_comes_back_from_whichever_folder_the_app_uses() {
        let root = tmp("both-folders");
        let archive = "psp-savedata.romora-saves.zip";
        let place = |name: &str| Bridge { dir: root.join(name), matching: SaveMatching::GameFolders, archive: Some(archive.into()) };
        let (picked, own, saves) = (place("picked"), place("own"), root.join("saves"));
        let rom = Path::new("/r/Game.iso");
        let write = |b: &Bridge, bytes: &[u8]| {
            std::fs::create_dir_all(b.dir.join("ULUS1")).unwrap();
            std::fs::write(b.dir.join("ULUS1/DATA.BIN"), bytes).unwrap();
        };
        let never = |_: &str, _: &[u8]| -> Result<bool, String> { panic!("nothing to ask") };
        let back = || [&own, &picked].map(|b| collect_from(b, &saves, rom, &|_| true, &never).unwrap());
        std::fs::create_dir_all(&saves).unwrap();
        write(&own, b"first");
        assert_eq!(back(), [1, 0]);
        // The player picks a folder: the save goes on there.
        let start = || [&picked, &own].map(|b| { put_in_place(&saves, b, rom).unwrap(); std::fs::read(b.dir.join("ULUS1/DATA.BIN")).unwrap() });
        assert_eq!(start(), [b"first", b"first"]);
        write(&picked, b"later");
        assert_eq!(back(), [0, 1]);
        assert_eq!(start(), [b"later", b"later"]);
        // Or the picked folder is an old one, and the app still uses its own.
        write(&own, b"latest");
        assert_eq!(back(), [1, 0]);
        assert_eq!(start(), [b"latest", b"latest"]);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_save_made_after_reinstalling_the_app_is_not_progress() {
        let (saves, app) = (tmp("again-saves"), tmp("again-app"));
        let bridge = Bridge { dir: app.clone(), matching: SaveMatching::Rom, archive: None };
        let rom = Path::new("/r/Game.gba");
        std::fs::write(saves.join("Game.sav"), b"good").unwrap();
        for installed in [1000, 1000, 2000, i64::MAX] {
            forget_if_reinstalled(&saves, &app, installed).unwrap();
            put_in_place(&saves, &bridge, rom).unwrap();
            assert_eq!(std::fs::read(app.join("Game.sav")).unwrap(), b"good", "{installed}");
            // The next copy starts a save of its own before Romora gets to it.
            std::fs::write(app.join("Game.sav"), if installed == 1000 { &b"good"[..] } else { b"new game" }).unwrap();
        }
        // The same copy played on.
        forget_if_reinstalled(&saves, &app, i64::MAX).unwrap();
        assert_eq!(collect_from(&bridge, &saves, rom, &|_| true, &|_, _| Ok(false)).unwrap(), 1);
        // Noted by an older Romora, which didn't say for which install.
        let known = Placed::from([(key(&app.join("Game.sav")), "hash".to_string())]);
        for (installed, kept) in [(1000, true), (i64::MAX, false)] {
            note_placed(&saves, &known).unwrap();
            forget_if_reinstalled(&saves, &app, installed).unwrap();
            assert_eq!(placed(&saves).contains_key(&key(&app.join("Game.sav"))), kept);
        }
        for d in [saves, app] { std::fs::remove_dir_all(d).ok(); }
    }

    #[test]
    fn a_save_that_did_not_reach_the_app_goes_in_again() {
        let (saves, copy) = (tmp("forget-saves"), tmp("forget-copy"));
        let rom = Path::new("/games/gba/Pokemon.gba");
        let bridge = Bridge { dir: copy.clone(), matching: SaveMatching::Rom, archive: None };
        std::fs::write(saves.join("Pokemon.sav"), b"synced").unwrap();
        // Copying it into the app fails, and the next pull brings the app's older save back.
        put_through(&saves, &bridge, rom, |_| Err("the app is busy".into())).unwrap_err();
        std::fs::write(copy.join("Pokemon.sav"), b"older").unwrap();
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
        assert_eq!(std::fs::read(copy.join("Pokemon.sav")).unwrap(), b"synced");
        std::fs::remove_dir_all(saves).ok();
        std::fs::remove_dir_all(copy).ok();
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
    fn the_current_save_goes_in_and_progress_comes_back() {
        let saves = tmp("saves");
        let emu = tmp("emu");
        let rom = Path::new("/games/gba/Pokemon.gba");
        std::fs::write(saves.join("Pokemon.sav"), b"synced").unwrap();

        let bridge = Bridge { dir: emu.clone(), matching: SaveMatching::Rom, archive: None };
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
        assert_eq!(std::fs::read(emu.join("Pokemon.sav")).unwrap(), b"synced");
        // The same on both sides: nothing to do.
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 0);

        // Progress made outside Romora stays while the game's save is the same one...
        std::fs::write(emu.join("Pokemon.sav"), b"elsewhere").unwrap();
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 0);
        // ...and a save that changed goes in, whatever the times say.
        let later = SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::File::options().write(true).open(emu.join("Pokemon.sav")).unwrap().set_modified(later).unwrap();
        std::fs::write(saves.join("Pokemon.sav"), b"from RomM").unwrap();
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
        assert_eq!(std::fs::read(emu.join("Pokemon.sav")).unwrap(), b"from RomM");
        // Not played since: an even newer synced save is not replaced by the old copy.
        std::fs::write(saves.join("Pokemon.sav"), b"newer from RomM").unwrap();
        assert_eq!(collect(&bridge, &saves, rom, SystemTime::UNIX_EPOCH).unwrap(), 0);

        // The game saves, with a clock that runs behind; it still comes back for sync.
        let later = SystemTime::now() - std::time::Duration::from_secs(60);
        std::fs::write(emu.join("Pokemon.sav"), b"played").unwrap();
        std::fs::File::options().write(true).open(emu.join("Pokemon.sav")).unwrap().set_modified(later).unwrap();
        assert_eq!(collect(&bridge, &saves, rom, SystemTime::UNIX_EPOCH).unwrap(), 1);
        assert_eq!(std::fs::read(saves.join("Pokemon.sav")).unwrap(), b"played");
        assert_eq!(modified(&saves.join("Pokemon.sav")), Some(later));

        std::fs::remove_dir_all(saves).ok();
        std::fs::remove_dir_all(emu).ok();
    }

    fn save_at(path: PathBuf, bytes: &[u8], seconds_from_now: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        let at = SystemTime::now() + std::time::Duration::from_secs(seconds_from_now);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
    }

    /// A game played in the emulator itself, without Romora.
    #[test]
    fn a_save_made_without_romora_is_found_once() {
        let (saves, emu) = (tmp("own-saves"), tmp("own-emu"));
        let rom = Path::new("/games/gba/Pokemon.gba");
        let bridge = Bridge { dir: emu.clone(), matching: SaveMatching::Rom, archive: None };
        let own = || own_saves(&bridge, &saves, rom).unwrap();

        save_at(emu.join("Pokemon.sav"), b"first", 5);
        assert!(own().files.is_empty() && own().saved.is_none(), "never played through Romora");
        std::fs::remove_file(emu.join("Pokemon.sav")).unwrap();

        std::fs::write(saves.join("Pokemon.sav"), b"synced").unwrap();
        put_in_place(&saves, &bridge, rom).unwrap();
        assert_eq!(own().files, ["Pokemon.sav"]);
        assert!(own().saved.is_none(), "what Romora put there isn't new");

        save_at(emu.join("Pokemon.sav"), b"played", 10);
        save_at(emu.join("Zelda.sav"), b"other", 10);
        assert!(own().saved.is_some());
        assert_eq!(own().files, ["Pokemon.sav"]);
        assert_eq!(collect(&bridge, &saves, rom, SystemTime::UNIX_EPOCH).unwrap(), 1);
        assert_eq!(std::fs::read(saves.join("Pokemon.sav")).unwrap(), b"played");
        let noted = std::fs::read(saves.join(PLACED)).unwrap();
        save_at(saves.join(PLACED), &noted, 20);
        assert!(own().saved.is_none(), "brought back already");

        // After a change of playthrough the emulator still has the other one's save.
        save_at(emu.join("Pokemon.sav"), b"other playthrough", 30);
        left_saves::note(&saves).unwrap();
        assert!(own().saved.is_none() && !own().files.is_empty());
        std::fs::remove_dir_all(saves).ok();
        std::fs::remove_dir_all(emu).ok();
    }

    #[test]
    fn a_new_folder_or_card_among_other_games_is_never_guessed() {
        for (matching, archive, mine, other) in [
            (SaveMatching::GameFolders, Some("psp.romora-saves.zip".to_string()), "ULUS1/DATA.BIN", "ULUS2/DATA.BIN"),
            (SaveMatching::Changed, None, "Crash_1.mcd", "Spyro_1.mcd"),
        ] {
            let (saves, emu) = (tmp("own-mine"), tmp("own-shared"));
            let rom = Path::new("/games/psp/Game.iso");
            let bridge = Bridge { dir: emu.clone(), matching, archive };
            // Earlier than Romora's note: the disk's clock can be a few ms behind `now()`.
            save_at(emu.join(mine), b"mine", 0);
            let past = SystemTime::now() - std::time::Duration::from_secs(5);
            std::fs::File::options().write(true).open(emu.join(mine)).unwrap().set_modified(past).unwrap();
            assert_eq!(collect(&bridge, &saves, rom, SystemTime::UNIX_EPOCH).unwrap(), 1);
            save_at(emu.join(other), b"new!", 10);
            assert!(own_saves(&bridge, &saves, rom).unwrap().saved.is_none(), "{matching:?}: another game's");
            save_at(emu.join(mine), b"more", 10);
            let own = own_saves(&bridge, &saves, rom).unwrap();
            assert!(own.saved.is_some() && own.files.len() == 1 && Path::new(&own.files[0]) == Path::new(mine), "{matching:?}: {own:?}");
            std::fs::remove_dir_all(saves).ok();
            std::fs::remove_dir_all(emu).ok();
        }
    }

    /// Stop on a computer, carry on with the handheld, and back: RomM only moves the archive.
    #[test]
    fn wind_waker_hd_goes_from_computer_to_handheld_and_back() {
        let m = crate::catalog::tests::profile("zeldawwhdrecomp");
        let rom = Path::new("/games/wiiu/The Wind Waker HD.wua");
        let archive = "wwhd-save.romora-saves.zip";
        for desktop in ["windows-x86_64", "linux-x86_64", "linux-aarch64", "macos-aarch64"] {
            let root = tmp(&format!("wwhd-{desktop}"));
            let (pc, phone) = (root.join("pc-saves"), root.join("phone-saves"));
            std::fs::create_dir_all(&pc).unwrap();
            std::fs::create_dir_all(&phone).unwrap();
            let install = root.join("app");
            let own = AppFolders { files: root.join("app-files"), data: root.join("app-data") };
            let at = Where { install: &install, program_dir: &install, rom, system: "wiiu", shared: None, provider: None, app_files: None };
            let on_pc = folder(&m.saves, desktop, &at).expect(desktop);
            let on_phone = folder(&m.saves, "android", &Where { app_files: Some(&own), ..at }).unwrap();
            assert_eq!(on_pc.dir, install.join("data/save"));
            assert_eq!(on_phone.dir, own.files.join("save"));
            assert_eq!((on_pc.archive.as_deref(), on_phone.archive.as_deref()), (Some(archive), Some(archive)));
            let sync = |from: &Path, to: &Path| std::fs::copy(from.join(archive), to.join(archive)).unwrap();
            let play = |bridge: &Bridge, text: &str| {
                std::fs::create_dir_all(bridge.dir.join("user")).unwrap();
                std::fs::create_dir_all(bridge.dir.join("common")).unwrap();
                std::fs::write(bridge.dir.join("user/cking.sav"), text).unwrap();
                std::fs::write(bridge.dir.join("user/cking_playlog.sav"), text).unwrap();
            };
            let save = |bridge: &Bridge| std::fs::read_to_string(bridge.dir.join("user/cking.sav")).unwrap();

            // A save made before Romora synced this port is taken along, not replaced.
            play(&on_pc, "Outset Island");
            assert_eq!(put_in_place(&pc, &on_pc, rom).unwrap().written, 0);
            assert_eq!(save(&on_pc), "Outset Island");
            assert_eq!(collect(&on_pc, &pc, rom, SystemTime::UNIX_EPOCH).unwrap(), 1);

            sync(&pc, &phone);
            put_in_place(&phone, &on_phone, rom).unwrap();
            assert_eq!(save(&on_phone), "Outset Island");
            play(&on_phone, "Windfall Island");
            assert_eq!(collect(&on_phone, &phone, rom, SystemTime::UNIX_EPOCH).unwrap(), 1);

            sync(&phone, &pc);
            assert!(!put_in_place(&pc, &on_pc, rom).unwrap().aside, "the computer's save was the one the handheld went on from");
            assert_eq!(save(&on_pc), "Windfall Island");
            assert_eq!(std::fs::read_to_string(on_pc.dir.join("user/cking_playlog.sav")).unwrap(), "Windfall Island");

            // Another save that reached RomM meanwhile wins only with this one kept in the backups.
            play(&on_pc, "played outside Romora");
            play(&on_phone, "Dragon Roost");
            collect(&on_phone, &phone, rom, SystemTime::UNIX_EPOCH).unwrap();
            sync(&phone, &pc);
            assert!(put_in_place(&pc, &on_pc, rom).unwrap().aside);
            assert_eq!(save(&on_pc), "Dragon Roost");
            assert!(pc.join(crate::saves::LOCAL_BACKUPS).join(archive).is_dir());
            std::fs::remove_dir_all(root).ok();
        }
    }

    #[test]
    fn a_raw_save_reaches_a_port_that_keeps_a_folder() {
        let (saves, root) = (tmp("raw-saves"), tmp("raw-port"));
        let card = root.join("USA/Card A");
        let bridge = Bridge { dir: card.clone(), matching: SaveMatching::Tree, archive: Some("dusklight-card-a.romora-saves.zip".into()) };
        let rom = Path::new("/games/ngc/Zelda.iso");
        std::fs::write(saves.join("zelda.gci"), b"raw").unwrap();
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
        assert_eq!(std::fs::read(card.join("zelda.gci")).unwrap(), b"raw");
        assert!(saves.join("dusklight-card-a.romora-saves.zip").is_file());
        // Played on: the raw file that started it doesn't come back over the progress.
        std::fs::write(card.join("zelda.gci"), b"played").unwrap();
        assert_eq!(collect(&bridge, &saves, rom, SystemTime::UNIX_EPOCH).unwrap(), 1);
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 0);
        assert_eq!(std::fs::read(card.join("zelda.gci")).unwrap(), b"played");
        // RomM's version tag doesn't make it a second save, nor does one an older Romora put in.
        let tagged = "zelda [2026-12-15_22-16-30-182].gci";
        std::fs::write(card.join(tagged), b"left over").unwrap();
        std::fs::write(saves.join(tagged), b"tagged").unwrap();
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 0, "not over progress without the player's yes");
        save_files::choose(&saves, tagged).unwrap();
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
        assert_eq!(std::fs::read(card.join("zelda.gci")).unwrap(), b"tagged");
        assert!(!card.join(tagged).exists());
        // A new one does, and the progress it replaces is kept.
        std::fs::write(saves.join("zelda.gci"), b"another").unwrap();
        save_files::choose(&saves, "zelda.gci").unwrap();
        assert_eq!(put_in_place(&saves, &bridge, rom).unwrap().written, 1);
        assert_eq!(std::fs::read(card.join("zelda.gci")).unwrap(), b"another");
        assert!(saves.join(crate::saves::LOCAL_BACKUPS).join("dusklight-card-a.romora-saves.zip").is_dir());
        std::fs::remove_dir_all(saves).ok();
        std::fs::remove_dir_all(root).ok();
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
    fn a_save_that_never_got_in_is_not_replaced_by_a_new_one() {
        let archive = "switch-saves.romora-saves.zip";
        for matching in [SaveMatching::GameFolders, SaveMatching::Tree, SaveMatching::Rom] {
            let packed = matching != SaveMatching::Rom;
            let (saves, emu, other) = (tmp("unplaced-saves"), tmp("unplaced-emu"), tmp("unplaced-other"));
            let rom = Path::new("/games/x/Game.bin");
            let bridge = |dir: &Path| Bridge { dir: dir.to_path_buf(), matching, archive: packed.then(|| archive.to_string()) };
            let (name, file) = if packed { (archive, "GAME/save") } else { ("Game.sav", "Game.sav") };
            let write = |dir: &Path, bytes: &[u8]| {
                std::fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
                std::fs::write(dir.join(file), bytes).unwrap();
            };
            // A first game, with no save anywhere: nothing to ask.
            let never = |_: &str, _: &[u8]| -> Result<bool, String> { panic!("nothing to ask") };
            write(&other, b"good");
            assert_eq!(collect_from(&bridge(&other), &saves, rom, &|_| true, &never).unwrap(), 1);
            let good = std::fs::read(saves.join(name)).unwrap();
            // Another program played the same game without that save, and RomM doesn't have it.
            write(&emu, b"new game");
            assert_eq!(collect_from(&bridge(&emu), &saves, rom, &|_| true, &|_, _| Ok(false)).unwrap(), 0);
            assert_eq!(std::fs::read(saves.join(name)).unwrap(), good, "the good save stays");
            assert_eq!(std::fs::read_dir(saves.join(crate::saves::LOCAL_BACKUPS).join(name)).unwrap().count(), 2, "both are in the backups");
            // It goes in at the next start, and what the game saves then is progress on it.
            put_in_place(&saves, &bridge(&emu), rom).unwrap();
            assert_eq!(std::fs::read(emu.join(file)).unwrap(), b"good");
            write(&emu, b"progress");
            assert_eq!(collect_from(&bridge(&emu), &saves, rom, &|_| true, &never).unwrap(), 1);
            // The other program has nothing new against it.
            assert_eq!(collect_from(&bridge(&other), &saves, rom, &|_| true, &never).unwrap(), 0);
            for d in [saves, emu, other] { std::fs::remove_dir_all(d).ok(); }
        }
    }

    #[test]
    fn a_waiting_game_never_takes_the_folder_of_the_one_played_after_it() {
        let (emu, x, y) = (tmp("two-emu"), tmp("two-x"), tmp("two-y"));
        let archive = "psp-savedata.romora-saves.zip";
        let bridge = Bridge { dir: emu.clone(), matching: SaveMatching::GameFolders, archive: Some(archive.into()) };
        let save = |folder: &str, at: u64| {
            let file = emu.join(folder).join("DATA.BIN");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, folder).unwrap();
            std::fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(at)).unwrap();
        };
        let mut waiting = super::super::records::Record::default();
        waiting.wait_for_saves(1000);
        save("ULUS1", 1500);
        // Its saves couldn't come back before the next game started in the same emulator.
        waiting.stop_waiting_from(2000);
        save("NPJH2", 2500);
        let rom = Path::new("/r/Game.iso");
        assert_eq!(collect_from(&bridge, &x, rom, &|t| waiting.wrote(t), &|_, _| Ok(false)).unwrap(), 1);
        assert_eq!(save_files::top_folders(&x.join(archive)), ["ULUS1".to_string()].into());
        let mut next = super::super::records::Record::default();
        next.wait_for_saves(2001);
        collect_from(&bridge, &y, rom, &|t| next.wrote(t), &|_, _| Ok(false)).unwrap();
        assert_eq!(save_files::top_folders(&y.join(archive)), ["NPJH2".to_string()].into());
        for d in [emu, x, y] { std::fs::remove_dir_all(d).ok(); }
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
