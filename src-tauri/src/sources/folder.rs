//! Games from a folder on this device, laid out the way RomM lays out its library:
//!
//! - `<root>/roms/<console>/<game>` (RomM's structure A),
//! - `<root>/<console>/roms/<game>` (structure B),
//! - `<root>/<console>/<game>` (a plain folder per console, or the `roms` folder itself).
//!
//! A game is a file, or a folder holding a multi-file game (discs plus optional `dlc`,
//! `patch`, `manual`... sub-folders, as in RomM). Console folders may use RomM slugs or the
//! names Batocera, RetroBat and ES-DE use; see [`crate::platforms`].
//!
//! Romora only reads this folder. It never renames, moves, deletes or writes files in it;
//! covers are copied into Romora's own cache.

use std::path::{Component, Path, PathBuf};

use super::{artwork, save_folder_name, Game, GameFile, RomSource};
use crate::library::{dir_size, Library};
use crate::platforms;
use crate::romm::{Details, Rom};
use crate::storage::Place;

pub const ID_PREFIX: &str = "local:";

/// The sub-folder RomM keeps ROMs in.
const ROMS_FOLDER: &str = "roms";
/// Folders at the library root that never hold games.
const NOT_CONSOLES: &[&str] = &["bios", "firmware", "saves", "states", "screenshots", "config", "assets", "resources"];
/// Files that sit next to ROMs but are not games.
const NOT_ROMS: &[&str] = &[
    "txt", "nfo", "pdf", "jpg", "jpeg", "png", "webp", "gif", "bmp", "xml", "json", "dat", "db", "ini", "cfg",
    "srm", "sav", "state", "eep", "fla", "sra", "mpk", "dsv", "mcd", "mcr", "rtc", "nv", "bak", "tmp", "romora-tmp",
];
/// Files that start a multi-file game, best first. Anything else falls back to the first file.
const MAIN_FILES: &[&str] = &["m3u", "cue", "gdi", "ccd", "mds", "chd", "iso", "cso", "pbp"];

pub struct FolderSource {
    root: PathBuf,
    pub id: String,
    pub legacy_ids: bool,
}

/// A console folder: where its games are and which console it is.
#[derive(Debug, PartialEq)]
struct ConsoleDir {
    games: PathBuf,
    folder_name: String,
}

/// One game found in the folder.
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    pub path: PathBuf,
    pub file_name: String,
    pub is_folder: bool,
    pub platform: String,
}

fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = read
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !hidden(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Finds the console folders, whichever layout the library uses.
fn console_dirs(root: &Path) -> Vec<ConsoleDir> {
    let roms = root.join(ROMS_FOLDER);
    // Structure A: everything lives under `roms/`. Like RomM, the layout is per library.
    if roms.is_dir() {
        return subdirs(&roms).into_iter().map(|d| ConsoleDir { folder_name: name_of(&d), games: d }).collect();
    }
    subdirs(root)
        .into_iter()
        .filter(|d| {
            let n = name_of(d).to_lowercase();
            !NOT_CONSOLES.contains(&n.as_str()) && n != ROMS_FOLDER
        })
        .map(|d| {
            let folder_name = name_of(&d);
            // Structure B keeps each console's games in its own `roms/`.
            let nested = d.join(ROMS_FOLDER);
            ConsoleDir { games: if nested.is_dir() { nested } else { d }, folder_name }
        })
        .collect()
}

/// `local:` plus the game's path inside the library, with `/` between parts.
fn id_for(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    Some(format!("{ID_PREFIX}{}", parts.join("/")))
}

/// Every game in the library, sorted by name.
pub fn scan(root: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    for console in console_dirs(root) {
        let platform = platforms::slug_for_folder(&console.folder_name);
        let Ok(read) = std::fs::read_dir(&console.games) else { continue };
        for e in read.flatten() {
            let file_name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            if hidden(&file_name) {
                continue;
            }
            let path = e.path();
            let is_folder = kind.is_dir();
            if is_folder {
                if main_file(&path).is_none() {
                    continue;
                }
            } else if !kind.is_file() || NOT_ROMS.contains(&ext_of(&path).as_str()) {
                continue;
            }
            let Some(id) = id_for(root, &path) else { continue };
            out.push(Entry { id, path, file_name, is_folder, platform: platform.clone() });
        }
    }
    out.sort_by_key(|e| title_from_file(&e.file_name, e.is_folder).to_lowercase());
    out
}

/// The file to launch in a multi-file game folder: a playlist or disc sheet if there is
/// one, otherwise the first file. Sub-folders (dlc, patch, manual...) are left alone.
pub fn main_file(dir: &Path) -> Option<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else { return None };
    let mut files: Vec<PathBuf> = read
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| !hidden(&name_of(p)) && !NOT_ROMS.contains(&ext_of(p).as_str()))
        .collect();
    files.sort();
    MAIN_FILES
        .iter()
        .find_map(|want| files.iter().find(|p| ext_of(p) == *want).cloned())
        .or_else(|| files.into_iter().next())
}

/// "Super Mario World (USA) [!].sfc" -> "Super Mario World", like RomM's name without tags.
pub fn title_from_file(file_name: &str, is_folder: bool) -> String {
    let stem = if is_folder {
        file_name
    } else {
        Path::new(file_name).file_stem().and_then(|s| s.to_str()).unwrap_or(file_name)
    };
    let mut out = String::new();
    let mut depth = 0i32;
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let clean = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() { stem.to_string() } else { clean }
}

impl FolderSource {
    pub fn new(root: PathBuf, id: String, legacy_ids: bool) -> Self {
        Self { root, id, legacy_ids }
    }

    fn routed_id(&self, id: &str) -> String {
        if self.legacy_ids { id.to_string() } else { format!("source:{}:{id}", self.id) }
    }

    fn raw_id<'a>(&self, id: &'a str) -> Result<&'a str, String> {
        let unknown = || format!("unknown game {id}");
        if self.legacy_ids { return Ok(id); }
        id.strip_prefix(&format!("source:{}:", self.id)).ok_or_else(unknown)
    }

    /// Every game in this folder.
    pub fn scan(&self) -> Vec<Entry> {
        scan(&self.root).into_iter().map(|mut e| { e.id = self.routed_id(&e.id); e }).collect()
    }

    /// Turns an id back into a game, refusing anything that would leave the library folder.
    pub fn entry(&self, id: &str) -> Result<Entry, String> {
        let unknown = || format!("unknown game {id}");
        let raw = self.raw_id(id)?;
        let rel = raw.strip_prefix(ID_PREFIX).ok_or_else(unknown)?;
        let parts: Vec<&str> = rel.split('/').collect();
        let safe = parts.len() >= 2
            && parts.iter().all(|p| {
                let mut c = Path::new(p).components();
                matches!((c.next(), c.next()), (Some(Component::Normal(_)), None)) && !p.contains(['\\', ':'])
            });
        if !safe {
            return Err(unknown());
        }
        let path = parts.iter().fold(self.root.clone(), |acc, p| acc.join(p));
        let file_name = parts[parts.len() - 1].to_string();
        // The console folder is the one holding the game, or the one above `roms/`.
        let mut console = parts[parts.len() - 2];
        if console.eq_ignore_ascii_case(ROMS_FOLDER) && parts.len() >= 3 {
            console = parts[parts.len() - 3];
        }
        Ok(Entry { id: id.to_string(), is_folder: path.is_dir(), platform: platforms::slug_for_folder(console), path, file_name })
    }

    fn launch_path(entry: &Entry) -> PathBuf {
        if entry.is_folder {
            main_file(&entry.path).unwrap_or_else(|| entry.path.clone())
        } else {
            entry.path.clone()
        }
    }

    fn to_game(&self, lib: &Library, entry: &Entry, artwork_on: bool) -> Game {
        let cached = lib.cached_artwork(&entry.id);
        let has_cover = cached.is_some()
            || artwork::beside(entry).is_some()
            || (artwork_on && artwork::may_have_thumbnail(lib, entry));
        Game {
            id: entry.id.clone(),
            name: title_from_file(&entry.file_name, entry.is_folder),
            platform_name: platforms::display_name(&entry.platform),
            platform: entry.platform.clone(),
            size: if entry.is_folder {
                dir_size(&entry.path)
            } else {
                entry.path.metadata().map(|m| m.len()).unwrap_or(0)
            },
            cover: cached.map(|p| p.to_string_lossy().into_owned()),
            has_cover,
            downloaded: true,
            deletable: false,
            last_played: None,
        }
    }
}

impl RomSource for FolderSource {
    async fn games(&self, lib: &Library, _refresh: bool) -> Result<Vec<Game>, String> {
        let root = self.root.clone();
        let entries = tauri::async_runtime::spawn_blocking(move || scan(&root)).await.map_err(|e| e.to_string())?;
        let artwork_on = lib.settings().folder_artwork;
        Ok(entries.iter().map(|e| { let mut e = e.clone(); e.id = self.routed_id(&e.id); self.to_game(lib, &e, artwork_on) }).collect())
    }

    async fn game_file(&self, lib: &Library, id: &str) -> Result<GameFile, String> {
        let entry = self.entry(id)?;
        let path = Self::launch_path(&entry);
        // When saves sync with RomM, a folder game shares its RomM twin's save folder.
        let twin = romm_twin(lib, &entry).await;
        let save_dir = match &twin {
            Some(rom) => crate::saves::game_dir(&lib.folder(Place::Saves), rom),
            None if self.legacy_ids => local_save_dir(&lib.folder(Place::Saves), &entry),
            None => lib.folder(Place::Saves).join("sources").join(crate::library::sanitize(&self.id))
                .join(crate::library::sanitize(&entry.platform)).join(save_folder_name(&entry.file_name, entry.is_folder)),
        };
        Ok(GameFile {
            id: entry.id.clone(),
            title: title_from_file(&entry.file_name, entry.is_folder),
            platform: entry.platform.clone(),
            sha1: None,
            downloaded: path.is_file(),
            save_dir,
            path,
            ra_id: twin.and_then(|r| r.ra_id()),
        })
    }

    async fn cover(&self, lib: &Library, id: &str) -> Result<Option<PathBuf>, String> {
        let entry = self.entry(id)?;
        let order = lib.artwork_order(id);
        for provider in order {
            let file = match provider {
                crate::settings::ArtworkSource::Local => artwork::local_cover(lib, &entry).await.ok().flatten(),
                crate::settings::ArtworkSource::Libretro => artwork::libretro_cover(lib, &entry).await.ok().flatten(),
                crate::settings::ArtworkSource::Romm => {
                    let target = artwork::cache_file(lib, id, provider);
                    if target.is_file() { Some(target) } else if !lib.settings().artwork().online { None } else {
                        let mut found = None;
                        for source in lib.sources() {
                            let crate::sources::Source::Romm(remote) = source else { continue };
                            let roms = match lib.roms_for_source(&remote.id, false).await { Ok(r) => r, Err(_) => continue };
                            if let Some(rom) = find_twin(&entry, &roms) {
                                let image = rom.path_cover_large.as_deref().or(rom.path_cover_small.as_deref());
                                if let Some(path) = image.filter(|p| !p.is_empty()) {
                                    let Ok(auth) = lib.romm_auth_for_source(&remote.id).await else { continue };
                                    if let Ok(response) = crate::romm::get_bounded(&auth, path).await {
                                        if let Ok(bytes) = artwork::read_image_response(response).await {
                                            if artwork::store(&target, &bytes).await.is_ok() { found = Some(target.clone()); break; }
                                        }
                                    }
                                }
                            }
                        }
                        found
                    }
                }
            };
            if file.is_some() { return Ok(file); }
        }
        Ok(None)
    }

    async fn details(&self, _lib: &Library, _id: &str) -> Result<Details, String> {
        // Nothing to look up without a server; the caller adds play time from this device.
        Ok(Details::default())
    }
}

/// Where a folder game's saves go when they don't sync with RomM:
/// `<saves>/<console slug>/<file name without extension>/`, the same shape RomM games use.
pub fn local_save_dir(saves_root: &Path, entry: &Entry) -> PathBuf {
    saves_root.join(crate::library::sanitize(&entry.platform)).join(save_folder_name(&entry.file_name, entry.is_folder))
}

/// The RomM game that is the same as a folder game: same console, then the same file
/// name, or failing that the same title.
pub fn find_twin<'a>(entry: &Entry, roms: &'a [Rom]) -> Option<&'a Rom> {
    let same_console = |r: &&Rom| platforms::same(&r.platform_slug, &entry.platform);
    let squash = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let exact: Vec<_> = roms.iter().filter(same_console).filter(|r| r.fs_name.eq_ignore_ascii_case(&entry.file_name)).collect();
    if exact.len() == 1 { return exact.first().copied(); }
    if exact.len() > 1 { return None; }
    let title = squash(&title_from_file(&entry.file_name, entry.is_folder));
    let candidates: Vec<_> = roms.iter().filter(same_console).filter(|r| {
        squash(&title_from_file(&r.fs_name, r.has_multiple_files)) == title
            || r.name.as_deref().is_some_and(|n| squash(n) == title)
    }).collect();
    if candidates.len() == 1 { candidates.first().copied() } else { None }
}

/// The folder game's RomM twin, when RomM is set up for saves and has the game.
pub async fn romm_twin(lib: &Library, entry: &Entry) -> Option<Rom> {
    if !lib.saves_on_romm() {
        return None;
    }
    let roms = lib.roms().await.ok()?;
    find_twin(entry, &roms).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("romora-folder-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Tmp(d)
        }
        fn file(&self, rel: &str) -> &Self {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
            self
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn found(root: &Path) -> Vec<(String, String)> {
        scan(root).into_iter().map(|e| (e.platform, e.id)).collect()
    }

    #[test]
    fn reads_romm_structure_a() {
        let t = Tmp::new("a");
        t.file("roms/snes/Chrono Trigger (USA).sfc")
            .file("roms/snes/Chrono Trigger (USA).png")
            .file("roms/megadrive/Sonic.md")
            .file("roms/psx/Final Fantasy VII/FF7 (Disc 1).cue")
            .file("roms/psx/Final Fantasy VII/FF7 (Disc 1).bin")
            .file("roms/psx/Final Fantasy VII/manual/ff7.pdf")
            .file("bios/psx/scph1001.bin");
        assert_eq!(
            found(&t.0),
            [
                ("snes".to_string(), "local:roms/snes/Chrono Trigger (USA).sfc".to_string()),
                ("psx".to_string(), "local:roms/psx/Final Fantasy VII".to_string()),
                ("genesis".to_string(), "local:roms/megadrive/Sonic.md".to_string()),
            ]
        );
    }

    #[test]
    fn reads_romm_structure_b_and_plain_folders() {
        let t = Tmp::new("b");
        t.file("gba/roms/Metroid Fusion.gba").file("gba/bios/gba_bios.bin").file("Nintendo 64/Mario 64.z64").file("bios/x.bin");
        assert_eq!(
            found(&t.0),
            [
                ("n64".to_string(), "local:Nintendo 64/Mario 64.z64".to_string()),
                ("gba".to_string(), "local:gba/roms/Metroid Fusion.gba".to_string()),
            ]
        );
    }

    #[test]
    fn ids_resolve_back_and_never_escape() {
        let t = Tmp::new("ids");
        t.file("roms/psx/FF7/FF7.m3u").file("roms/psx/FF7/FF7 (Disc 1).chd").file("gba/roms/Zelda.gba");
        let src = FolderSource::new(t.0.clone(), "legacy".into(), true);
        let ff7 = src.entry("local:roms/psx/FF7").unwrap();
        assert_eq!(ff7.platform, "psx");
        assert!(ff7.is_folder);
        assert_eq!(FolderSource::launch_path(&ff7), t.0.join("roms/psx/FF7/FF7.m3u"));
        assert_eq!(src.entry("local:gba/roms/Zelda.gba").unwrap().platform, "gba");
        for bad in ["local:../etc/passwd", "local:snes/../../x", "local:snes", "local:/abs/x", "romm:1", "local:a/C:x"] {
            assert!(src.entry(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn source_ids_are_namespaced_and_still_resolve_within_their_folder() {
        let t = Tmp::new("namespaced");
        t.file("roms/snes/Zelda.sfc");
        let a = FolderSource::new(t.0.clone(), "server-a".into(), false);
        let b = FolderSource::new(t.0.clone(), "server-b".into(), false);
        let a_id = a.scan()[0].id.clone();
        let b_id = b.scan()[0].id.clone();
        assert_ne!(a_id, b_id);
        assert!(a.entry(&a_id).unwrap().path.is_file());
        assert!(b.entry(&a_id).is_err());
        assert!(a_id.starts_with("source:server-a:local:"));
    }

    #[test]
    fn titles_drop_tags() {
        assert_eq!(title_from_file("Super Mario World (USA) [!].sfc", false), "Super Mario World");
        assert_eq!(title_from_file("Final Fantasy VII (Disc 1)", true), "Final Fantasy VII");
        assert_eq!(title_from_file("(Hack).gba", false), "(Hack)");
    }

    #[test]
    fn scanning_changes_nothing_on_disk() {
        let t = Tmp::new("ro");
        t.file("roms/snes/A.sfc").file("roms/snes/A.srm").file("roms/psx/B/B.cue");
        let before = dir_listing(&t.0);
        scan(&t.0);
        assert_eq!(dir_listing(&t.0), before);
    }

    fn dir_listing(root: &Path) -> Vec<PathBuf> {
        let mut out = vec![];
        for d in std::fs::read_dir(root).unwrap().flatten() {
            out.push(d.path());
            if d.path().is_dir() {
                out.extend(dir_listing(&d.path()));
            }
        }
        out.sort();
        out
    }

    fn rom(id: i64, slug: &str, fs_name: &str, name: Option<&str>) -> Rom {
        Rom {
            id,
            name: name.map(str::to_string),
            fs_name: fs_name.into(),
            platform_slug: slug.into(),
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

    #[test]
    fn finds_the_romm_twin() {
        let entry = |platform: &str, file: &str| Entry {
            id: String::new(),
            path: PathBuf::new(),
            file_name: file.into(),
            is_folder: false,
            platform: platform.into(),
        };
        let roms = [
            rom(1, "snes", "Chrono Trigger (USA).sfc", Some("Chrono Trigger")),
            rom(2, "ps", "Crash Bandicoot (Europe).chd", None),
            rom(3, "gba", "Chrono Trigger (USA).sfc", None),
        ];
        assert_eq!(find_twin(&entry("snes", "chrono trigger (usa).sfc"), &roms).map(|r| r.id), Some(1));
        assert_eq!(find_twin(&entry("snes", "Chrono Trigger (Japan).sfc"), &roms).map(|r| r.id), Some(1));
        // Older RomM servers call PlayStation "ps".
        assert_eq!(find_twin(&entry("psx", "Crash Bandicoot (USA).cue"), &roms).map(|r| r.id), Some(2));
        assert!(find_twin(&entry("n64", "Chrono Trigger (USA).sfc"), &roms).is_none());
    }

    #[test]
    fn ambiguous_title_matches_do_not_choose_a_romm_twin() {
        let entry = Entry { id: String::new(), path: PathBuf::new(), file_name: "Chrono Trigger (USA).sfc".into(), is_folder: false, platform: "snes".into() };
        let roms = [
            rom(1, "snes", "Chrono Trigger (USA).sfc", Some("Chrono Trigger")),
            rom(2, "snes", "Chrono Trigger (Europe).sfc", Some("Chrono Trigger")),
        ];
        // Exact file names still win, while title-only ambiguity never picks the first server row.
        assert_eq!(find_twin(&entry, &roms).map(|r| r.id), Some(1));
        let other_region = Entry { file_name: "Chrono Trigger (Japan).sfc".into(), ..entry };
        assert!(find_twin(&other_region, &roms).is_none());
    }

    #[test]
    fn local_saves_match_the_romm_layout() {
        let e = Entry {
            id: String::new(),
            path: PathBuf::new(),
            file_name: "Zelda (USA).sfc".into(),
            is_folder: false,
            platform: "snes".into(),
        };
        let r = rom(1, "snes", "Zelda (USA).sfc", None);
        let root = Path::new("/saves");
        assert_eq!(local_save_dir(root, &e), crate::saves::game_dir(root, &r));
    }
}
