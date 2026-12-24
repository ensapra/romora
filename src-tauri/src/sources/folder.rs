//! Games from a folder on this device. Layouts are read by [`super::layout`]: RomM's
//! (`roms/<console>/`, `<console>/roms/`), a plain or loosely named folder per console
//! (`gba`, `romm_gba`, `Game Boy Advance`), games in sub-folders at any depth, and loose ROMs
//! whose file type names their console.
//!
//! A game is a file, or a folder holding a multi-file game (discs plus optional `dlc`,
//! `patch`, `manual`... sub-folders, as in RomM). Console folders may use RomM slugs or the
//! names Batocera, RetroBat and ES-DE use; see [`crate::platforms`].
//!
//! Romora only reads this folder. It never renames, moves, deletes or writes files in it;
//! covers are copied into Romora's own cache.

use std::path::{Component, Path, PathBuf};

use super::layout::{self, Tree};
use super::{artwork, save_folder_name, Game, GameFile, RomSource};
use crate::library::{dir_size, Library};
use crate::platforms;
use crate::romm::{Details, Rom};
use crate::storage::Place;

pub use super::layout::title_from_file;

pub const ID_PREFIX: &str = "local:";

pub struct FolderSource {
    root: PathBuf,
    pub id: String,
    pub legacy_ids: bool,
    primary_downloads: bool,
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

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The folder on disk, read lazily so game folders' insides are never walked.
struct Disk<'a> {
    root: &'a Path,
    primary_downloads: bool,
}

impl Tree for Disk<'_> {
    fn list(&self, dir: &str) -> Vec<(String, bool)> {
        let path = dir.split('/').filter(|p| !p.is_empty()).fold(self.root.to_path_buf(), |acc, p| acc.join(p));
        let Ok(read) = std::fs::read_dir(path) else { return Vec::new() };
        read.flatten()
            .filter_map(|e| {
                let kind = e.file_type().ok()?;
                let name = e.file_name().to_string_lossy().into_owned();
                if self.primary_downloads && ((dir.is_empty() && kind.is_dir() && name == "sources") || name.ends_with(".part")) {
                    return None;
                }
                (kind.is_dir() || kind.is_file()).then_some((name, kind.is_dir()))
            })
            .collect()
    }
}

/// Every game in the library, sorted by name.
pub fn scan(root: &Path) -> Vec<Entry> {
    scan_disk(root, false)
}

fn scan_disk(root: &Path, primary_downloads: bool) -> Vec<Entry> {
    let mut out: Vec<Entry> = layout::find_games(&Disk { root, primary_downloads })
        .into_iter()
        .map(|f| {
            let path = f.path.split('/').fold(root.to_path_buf(), |acc, p| acc.join(p));
            Entry { id: format!("{ID_PREFIX}{}", f.path), file_name: name_of(&path), path, is_folder: f.is_folder, platform: f.platform }
        })
        .collect();
    out.sort_by_key(|e| title_from_file(&e.file_name, e.is_folder).to_lowercase());
    out
}

/// The file to launch in a multi-file game folder: a playlist or disc sheet if there is
/// one, otherwise the first file. Sub-folders (dlc, patch, manual...) are left alone.
pub fn main_file(dir: &Path) -> Option<PathBuf> {
    let files: Vec<String> = Disk { root: dir, primary_downloads: false }.list("").into_iter().filter(|(_, d)| !d).map(|(n, _)| n).collect();
    layout::choose_main(&files).map(|name| dir.join(name))
}

impl FolderSource {
    pub fn new(root: PathBuf, id: String, legacy_ids: bool) -> Self {
        Self { root, id, legacy_ids, primary_downloads: false }
    }

    pub fn downloaded(root: PathBuf, id: String, legacy_ids: bool) -> Self {
        Self { root, id, legacy_ids, primary_downloads: true }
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
    #[cfg(test)]
    pub fn scan(&self) -> Vec<Entry> {
        scan_disk(&self.root, self.primary_downloads).into_iter().map(|mut e| { e.id = self.routed_id(&e.id); e }).collect()
    }

    /// Turns an id back into a game, refusing anything that would leave the library folder.
    pub fn entry(&self, id: &str) -> Result<Entry, String> {
        let unknown = || format!("unknown game {id}");
        let raw = self.raw_id(id)?;
        let rel = raw.strip_prefix(ID_PREFIX).ok_or_else(unknown)?;
        let parts: Vec<&str> = rel.split('/').collect();
        let safe = parts.iter().all(|p| {
                let mut c = Path::new(p).components();
                matches!((c.next(), c.next()), (Some(Component::Normal(_)), None)) && !p.contains(['\\', ':'])
            });
        if !safe {
            return Err(unknown());
        }
        let path = parts.iter().fold(self.root.clone(), |acc, p| acc.join(p));
        let file_name = parts[parts.len() - 1].to_string();
        let is_folder = path.is_dir();
        // The same console the scan gives: from the folders above the game and its file type.
        let launch = if is_folder { main_file(&path).map(|p| name_of(&p)) } else { Some(file_name.clone()) };
        let ext = launch.as_deref().map(layout::ext_of).unwrap_or_default();
        let platform = layout::platform_for(&parts[..parts.len() - 1], &ext).unwrap_or_else(|| "unknown".into());
        Ok(Entry { id: id.to_string(), is_folder, platform, path, file_name })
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
            igdb: None,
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
            save_only: false,
        }
    }
}

impl RomSource for FolderSource {
    async fn games(&self, lib: &Library, _refresh: bool) -> Result<Vec<Game>, String> {
        let root = self.root.clone();
        let primary_downloads = self.primary_downloads;
        let entries = tauri::async_runtime::spawn_blocking(move || scan_disk(&root, primary_downloads)).await.map_err(|e| e.to_string())?;
        let artwork_on = crate::addons::pictures::covers_on();
        Ok(entries.iter().map(|e| { let mut e = e.clone(); e.id = self.routed_id(&e.id); self.to_game(lib, &e, artwork_on) }).collect())
    }

    async fn game_file(&self, lib: &Library, id: &str) -> Result<GameFile, String> {
        let entry = self.entry(id)?;
        let path = Self::launch_path(&entry);
        // When saves sync with RomM, a folder game shares its RomM twin's save folder.
        let twin = romm_twin(lib, &entry).await;
        let save_dir = match &twin {
            Some(rom) => crate::saves::game_dir(&lib.folder(Place::Saves), rom),
            None if self.primary_downloads && self.legacy_ids => {
                let relative = entry.path.strip_prefix(&self.root).map_err(|e| e.to_string())?;
                let platform = relative.parent().and_then(|p| p.iter().next());
                let root = lib.folder(Place::Saves);
                let platform_dir = platform.map_or_else(|| root.join(&entry.platform), |slug| root.join(slug));
                platform_dir.join(save_folder_name(&entry.file_name, entry.is_folder))
            }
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
            ra_id: twin.as_ref().and_then(|r| r.ra_id()),
            igdb: twin.and_then(|r| r.igdb_id()),
        })
    }

    async fn cover(&self, lib: &Library, id: &str, size: artwork::ArtSize) -> Result<Option<PathBuf>, String> {
        let entry = self.entry(id)?;
        let order = lib.artwork_order(id);
        for provider in order {
            let file = match provider {
                crate::settings::ArtworkSource::Local => artwork::local_cover(lib, &entry).await.ok().flatten(),
                crate::settings::ArtworkSource::Online => artwork::online_cover(lib, &entry).await.ok().flatten(),
                crate::settings::ArtworkSource::Romm => {
                    let cached = artwork::cached_from(lib, id, provider, size);
                    if cached.is_some() && size == artwork::ArtSize::Small { cached } else {
                        let mut found = None;
                        for source in lib.sources() {
                            let crate::sources::Source::Romm(remote) = source else { continue };
                            let roms = match lib.roms_for_source(&remote.id, false).await { Ok(r) => r, Err(_) => continue };
                            if let Some(rom) = find_twin(&entry, &roms) {
                                found = artwork::romm_cover(lib, id, &remote.id, rom, size).await;
                                if found.is_some() { break; }
                            }
                        }
                        found.or(cached)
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
    fn disconnected_downloads_only_show_completed_primary_games() {
        let t = Tmp::new("downloaded");
        t.file("gba/Complete.gba")
            .file("gba/Partial.gba.part")
            .file("sources/other/gba/Other.gba");
        let games = FolderSource::downloaded(t.0.clone(), "legacy".into(), true).scan();
        assert_eq!(games.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["local:gba/Complete.gba"]);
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
        for bad in ["local:../etc/passwd", "local:snes/../../x", "local:", "local:snes//x", "local:/abs/x", "romm:1", "local:a/C:x"] {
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
            igdb_id: None,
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
