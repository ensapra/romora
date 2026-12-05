//! Metadata-only scanner for Android Storage Access Framework document trees.
//!
//! SAF URIs stay opaque. This module indexes provider metadata and only stages a game's files
//! when that game is opened, preserving the selected folder's relative layout for cue sheets
//! and playlists.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use tauri::{AppHandle, Wry};

use super::{Game, GameFile, RomSource, save_folder_name};
use crate::{
    android_storage::{self, SafEntry},
    platforms,
};
use crate::{library::Library, romm::Details, storage::Place};
use crate::settings::ArtworkSource;

const ROMS_FOLDER: &str = "roms";
const NOT_CONSOLES: &[&str] = &[
    "bios",
    "firmware",
    "saves",
    "states",
    "screenshots",
    "config",
    "assets",
    "resources",
];
const NOT_ROMS: &[&str] = &[
    "txt",
    "nfo",
    "pdf",
    "jpg",
    "jpeg",
    "png",
    "webp",
    "gif",
    "bmp",
    "xml",
    "json",
    "dat",
    "db",
    "ini",
    "cfg",
    "srm",
    "sav",
    "state",
    "eep",
    "fla",
    "sra",
    "mpk",
    "dsv",
    "mcd",
    "mcr",
    "rtc",
    "nv",
    "bak",
    "tmp",
    "romora-tmp",
];
const MAIN_FILES: &[&str] = &[
    "m3u", "cue", "gdi", "ccd", "mds", "chd", "iso", "cso", "pbp",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafGame {
    pub id: String,
    /// Path relative to the chosen tree, using `/` regardless of document provider.
    pub relative_path: String,
    pub uri: String,
    pub file_name: String,
    pub platform: String,
    pub size: u64,
    pub is_folder: bool,
    /// Relative path to the launch file inside a staged folder game.
    pub launch_relative: Option<String>,
    /// Provider metadata digest used to invalidate stale private staging after a changed source.
    pub fingerprint: String,
}

/// A persisted Android document tree. The source stays as an opaque SAF URI; scanning reads
/// provider metadata, while launching stages just the selected game into private storage.
pub struct SafFolderSource {
    pub id: String,
    pub uri: String,
    pub label: String,
    pub legacy_ids: bool,
}

impl SafFolderSource {
    fn game_id(&self, game: &SafGame) -> String {
        if self.legacy_ids {
            game.id
                .strip_prefix(&format!("source:{}:", self.id))
                .unwrap_or(&game.id)
                .to_string()
        } else {
            game.id.clone()
        }
    }

    async fn game(&self, lib: &Library, id: &str) -> Result<SafGame, String> {
        scan_tree(&lib.app_handle, &self.uri, &self.id)
            .await?
            .into_iter()
            .find(|game| self.game_id(game) == id)
            .ok_or_else(|| {
                format!(
                    "Game is unavailable in {}. Check folder access.",
                    self.label
                )
            })
    }
}

impl RomSource for SafFolderSource {
    async fn games(&self, lib: &Library, _refresh: bool) -> Result<Vec<Game>, String> {
        let metadata = android_storage::list_tree(&lib.app_handle, &self.uri).await?;
        let entries = scan_entries(&self.id, &metadata);
        let online = lib.settings().artwork().online;
        let has_romm_source = online && lib.sources().iter().any(|source| matches!(source, super::Source::Romm(_)));
        Ok(entries
            .into_iter()
            .map(|entry| {
                let id = self.game_id(&entry);
                let cached = lib.cached_artwork(&id);
                let has_cover = cached.is_some() || has_local_cover(&metadata, &entry)
                    || (online && crate::platforms::libretro_system(&entry.platform).is_some())
                    || has_romm_source;
                Game {
                    id,
                    name: title(&entry.file_name, entry.is_folder),
                    platform_name: platforms::display_name(&entry.platform),
                    platform: entry.platform,
                    size: entry.size,
                    has_cover,
                    last_played: None,
                    cover: cached.map(|path| path.to_string_lossy().into_owned()),
                    downloaded: true,
                    deletable: false,
                }
            })
            .collect())
    }

    async fn game_file(&self, lib: &Library, id: &str) -> Result<GameFile, String> {
        let entry = self.game(lib, id).await?;
        let root = android_storage::managed_root(&lib.app_handle)
            .await?
            .join("staged");
        let key = entry.id.rsplit(':').next().unwrap_or("game");
        let source_root = root.join(crate::library::sanitize(&self.id));
        let game_dir = source_root.join(key);
        let path = if entry.is_folder {
            let launch = entry
                .launch_relative
                .as_deref()
                .ok_or("The game folder has no launch file")?;
            let launch = launch
                .split('/')
                .fold(game_dir.clone(), |acc, part| acc.join(part));
            let marker = game_dir.join(".romora-staged");
            let current = std::fs::read_to_string(&marker).ok().as_deref() == Some(&entry.fingerprint);
            if !launch.is_file() || !current {
                let temp = source_root.join(format!(".staging-{key}"));
                let _ = std::fs::remove_dir_all(&temp);
                std::fs::create_dir_all(&source_root).map_err(|e| e.to_string())?;
                if let Err(error) = stage_game(&lib.app_handle, &self.uri, &entry, &temp).await {
                    let _ = std::fs::remove_dir_all(&temp);
                    return Err(error);
                }
                if let Err(error) = std::fs::write(temp.join(".romora-staged"), &entry.fingerprint) {
                    let _ = std::fs::remove_dir_all(&temp);
                    return Err(error.to_string());
                }
                let _ = std::fs::remove_dir_all(&game_dir);
                if let Err(error) = std::fs::rename(&temp, &game_dir) {
                    let _ = std::fs::remove_dir_all(&temp);
                    return Err(format!("Could not finish staging the game: {error}"));
                }
            }
            launch
        } else {
            let file_root = source_root.join(format!("file-{}", key));
            let target = file_root.join(crate::library::sanitize(&entry.file_name));
            let marker = file_root.join(".romora-staged");
            let current = std::fs::read_to_string(&marker).ok().as_deref() == Some(&entry.fingerprint);
            if !target.is_file() || !current {
                std::fs::create_dir_all(&file_root).map_err(|e| e.to_string())?;
                let temp = file_root.join(".romora-copying");
                let _ = std::fs::remove_file(&temp);
                if let Err(error) = stage_game(&lib.app_handle, &self.uri, &entry, &temp).await {
                    let _ = std::fs::remove_file(&temp);
                    return Err(error);
                }
                let _ = std::fs::remove_file(&target);
                if let Err(error) = std::fs::rename(&temp, &target) {
                    let _ = std::fs::remove_file(&temp);
                    return Err(format!("Could not finish staging the game: {error}"));
                }
                std::fs::write(&marker, &entry.fingerprint).map_err(|e| e.to_string())?;
            }
            target
        };
        let save_dir = lib
            .folder(Place::Saves)
            .join("sources")
            .join(crate::library::sanitize(&self.id))
            .join(crate::library::sanitize(&entry.platform))
            .join(save_folder_name(&entry.file_name, entry.is_folder));
        Ok(GameFile {
            id: id.to_string(),
            title: title(&entry.file_name, entry.is_folder),
            platform: entry.platform,
            sha1: None,
            path,
            downloaded: true,
            save_dir,
            ra_id: None,
        })
    }

    async fn cover(&self, lib: &Library, id: &str) -> Result<Option<PathBuf>, String> {
        let game = self.game(lib, id).await?;
        let custom = crate::sources::artwork::custom_cache_file(lib, id);
        if custom.is_file() { return Ok(Some(custom)); }
        for provider in lib.artwork_order(id) {
            let found = match provider {
                ArtworkSource::Local => local_cover(lib, id, &self.uri, &game).await.ok().flatten(),
                ArtworkSource::Romm => romm_cover(lib, id, &game).await.ok().flatten(),
                ArtworkSource::Libretro => {
                    let names = artwork_names(&game);
                    crate::sources::artwork::libretro_cover_named(lib, id, &game.platform, &names).await.ok().flatten()
                }
            };
            if found.is_some() { return Ok(found); }
        }
        Ok(None)
    }

    async fn details(&self, _lib: &Library, _id: &str) -> Result<Details, String> {
        Ok(Details::default())
    }
}

fn has_local_cover(entries: &[SafEntry], game: &SafGame) -> bool {
    const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp"];
    let parent = if game.is_folder { game.relative_path.as_str() } else { parent_path(&game.relative_path) };
    let stems = if game.is_folder {
        vec!["cover".to_string(), "boxart".to_string(), "folder".to_string(), game.file_name.to_lowercase()]
    } else {
        vec![Path::new(&game.file_name).file_stem().unwrap_or_default().to_string_lossy().to_lowercase()]
    };
    entries.iter().any(|entry| !entry.is_dir && parent_path(&entry.relative_path) == parent
        && IMAGE_EXTS.contains(&extension(&entry.name).as_str())
        && stems.iter().any(|stem| Path::new(&entry.name).file_stem().unwrap_or_default().to_string_lossy().eq_ignore_ascii_case(stem)))
}

fn artwork_names(game: &SafGame) -> Vec<String> {
    let mut names = vec![if game.is_folder { game.file_name.clone() } else {
        Path::new(&game.file_name).file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }];
    if let Some(launch) = &game.launch_relative {
        let stem = Path::new(launch).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        names.push(stem.trim_end_matches(" (Disc 1)").to_string());
        names.push(stem);
    }
    names.dedup();
    names
}

async fn local_cover(lib: &Library, id: &str, tree_uri: &str, game: &SafGame) -> Result<Option<PathBuf>, String> {
    const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp"];
    let entries = android_storage::list_tree(&lib.app_handle, tree_uri).await?;
    let folder = if game.is_folder { game.relative_path.clone() } else { parent_path(&game.relative_path).to_string() };
    let mut wanted = if game.is_folder {
        vec!["cover".to_string(), "boxart".to_string(), "folder".to_string(), game.file_name.to_lowercase()]
    } else {
        vec![Path::new(&game.file_name).file_stem().unwrap_or_default().to_string_lossy().to_lowercase()]
    };
    wanted.sort();
    let candidate = entries.iter().find(|entry| {
        !entry.is_dir && parent_path(&entry.relative_path) == folder
            && IMAGE_EXTS.contains(&extension(&entry.name).as_str())
            && wanted.iter().any(|stem| Path::new(&entry.name).file_stem().unwrap_or_default().to_string_lossy().eq_ignore_ascii_case(stem))
    });
    let Some(candidate) = candidate else { return Ok(None); };
    let fingerprint = sha1_smol::Sha1::from(format!("{}:{}:{}", candidate.uri, candidate.size.unwrap_or(0), candidate.modified_ms.unwrap_or(0)).as_str()).digest().to_string();
    let target = crate::sources::artwork::cache_file(lib, id, ArtworkSource::Local);
    let marker = target.with_extension("source");
    if target.is_file() && std::fs::read_to_string(&marker).ok().as_deref() == Some(&fingerprint) {
        return Ok(Some(target));
    }
    let root = android_storage::managed_root(&lib.app_handle).await?;
    let temp = root.join(format!("artwork-{}.tmp", sha1_smol::Sha1::from(id).digest()));
    let staged = android_storage::copy_document_limited(&lib.app_handle, &candidate.uri, &temp, 8 * 1024 * 1024).await?;
    let bytes = tokio::fs::read(&staged).await.map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&staged);
    let bytes = bytes?;
    if !crate::sources::artwork::valid_image(&bytes) { return Ok(None); }
    crate::sources::artwork::store(&target, &bytes).await?;
    tokio::fs::write(marker, fingerprint).await.map_err(|e| e.to_string())?;
    Ok(Some(target))
}

async fn romm_cover(lib: &Library, id: &str, game: &SafGame) -> Result<Option<PathBuf>, String> {
    let target = crate::sources::artwork::cache_file(lib, id, ArtworkSource::Romm);
    if target.is_file() { return Ok(Some(target)); }
    if !lib.settings().artwork().online { return Ok(None); }
    let entry = super::folder::Entry { id: game.id.clone(), path: PathBuf::new(), file_name: game.file_name.clone(), is_folder: game.is_folder, platform: game.platform.clone() };
    let mut exact = Vec::new();
    let mut titled = Vec::new();
    for source in lib.sources() {
        let super::Source::Romm(remote) = source else { continue; };
        let Ok(roms) = lib.roms_for_source(&remote.id, false).await else { continue; };
        let Some(rom) = super::folder::find_twin(&entry, &roms) else { continue; };
        let matched = (remote.id.clone(), rom.clone());
        if crate::platforms::same(&rom.platform_slug, &game.platform) && rom.fs_name.eq_ignore_ascii_case(&game.file_name) {
            exact.push(matched);
        } else {
            titled.push(matched);
        }
    }
    let (source_id, rom) = match exact.len() {
        1 => exact.remove(0),
        n if n > 1 => return Ok(None),
        _ if titled.len() == 1 => titled.remove(0),
        _ => return Ok(None),
    };
    let Some(path) = rom.path_cover_large.as_deref().or(rom.path_cover_small.as_deref()).filter(|path| !path.is_empty()) else { return Ok(None); };
    let Ok(auth) = lib.romm_auth_for_source(&source_id).await else { return Ok(None); };
    let Ok(response) = crate::romm::get_bounded(&auth, path).await else { return Ok(None); };
    let Ok(bytes) = crate::sources::artwork::read_image_response(response).await else { return Ok(None); };
    crate::sources::artwork::store(&target, &bytes).await?;
    Ok(Some(target))
}

fn normalized(value: &str) -> String {
    value.trim_matches('/').replace('\\', "/")
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_rom_file(entry: &SafEntry) -> bool {
    !entry.name.starts_with('.') && !NOT_ROMS.contains(&extension(&entry.name).as_str())
}

fn main_file<'a>(files: &[&'a SafEntry]) -> Option<&'a SafEntry> {
    MAIN_FILES
        .iter()
        .find_map(|want| {
            files
                .iter()
                .copied()
                .find(|entry| extension(&entry.name) == *want)
        })
        .or_else(|| files.first().copied())
}

fn title(file_name: &str, is_folder: bool) -> String {
    let stem = if is_folder {
        file_name
    } else {
        file_name
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(file_name)
    };
    let mut out = String::new();
    let mut depth = 0_i32;
    for ch in stem.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let clean = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        stem.to_string()
    } else {
        clean
    }
}

fn parent_path(path: &str) -> &str {
    path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
}

fn base(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn is_parent_path(parent: &str, child: &str) -> bool {
    !parent.is_empty()
        && child
            .strip_prefix(parent)
            .is_some_and(|tail| tail.starts_with('/'))
}

fn safe_relative_path(path: &str) -> bool {
    !path.starts_with('/')
        && !path.contains(['\\', ':', '\0'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn children<'a>(entries: &'a [SafEntry], parent: &str) -> Vec<&'a SafEntry> {
    entries
        .iter()
        .filter(|entry| parent_path(&entry.relative_path) == parent)
        .collect()
}

/// Apply the same console folder layouts and file filtering as the desktop folder scanner.
pub fn scan_entries(source_id: &str, input: &[SafEntry]) -> Vec<SafGame> {
    let entries: Vec<SafEntry> = input
        .iter()
        .filter_map(|entry| {
            let mut entry = entry.clone();
            entry.relative_path = normalized(&entry.relative_path);
            safe_relative_path(&entry.relative_path).then_some(entry)
        })
        .collect();
    let directories: HashSet<&str> = entries
        .iter()
        .filter(|e| e.is_dir)
        .map(|e| e.relative_path.as_str())
        .collect();
    let root_console_dirs: Vec<&SafEntry> = entries
        .iter()
        .filter(|e| {
            e.is_dir && parent_path(&e.relative_path).is_empty() && !e.name.starts_with('.')
        })
        .collect();

    let roms_root = root_console_dirs
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(ROMS_FOLDER));
    let consoles: Vec<(String, String)> = if let Some(roms) = roms_root {
        entries
            .iter()
            .filter(|e| {
                e.is_dir
                    && parent_path(&e.relative_path) == roms.relative_path
                    && !e.name.starts_with('.')
            })
            .map(|e| (e.relative_path.clone(), e.name.clone()))
            .collect()
    } else {
        root_console_dirs
            .iter()
            .filter(|e| {
                let lower = e.name.to_lowercase();
                lower != ROMS_FOLDER && !NOT_CONSOLES.contains(&lower.as_str())
            })
            .map(|console| {
                let nested = format!("{}/{}", console.relative_path, ROMS_FOLDER);
                if directories.contains(nested.as_str()) {
                    (nested, console.name.clone())
                } else {
                    (console.relative_path.clone(), console.name.clone())
                }
            })
            .collect()
    };

    let mut out = Vec::new();
    for (games_dir, console_name) in consoles {
        let platform = platforms::slug_for_folder(&console_name);
        for entry in children(&entries, &games_dir) {
            if entry.name.starts_with('.') {
                continue;
            }
            let is_folder = entry.is_dir;
            let mut files: Vec<&SafEntry> = if is_folder {
                entries
                    .iter()
                    .filter(|f| {
                        !f.is_dir
                            && parent_path(&f.relative_path) == entry.relative_path
                            && is_rom_file(f)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            files.sort_by_key(|file| file.relative_path.to_lowercase());
            let launch_file = if is_folder { main_file(&files) } else { None };
            if is_folder && launch_file.is_none() {
                continue;
            }
            if !is_folder && !is_rom_file(entry) {
                continue;
            }

            let size = if is_folder {
                entries
                    .iter()
                    .filter(|candidate| {
                        !candidate.is_dir
                            && is_rom_file(candidate)
                            && (candidate.relative_path == entry.relative_path
                                || is_parent_path(&entry.relative_path, &candidate.relative_path))
                    })
                    .fold(0_u64, |sum, candidate| {
                        sum.saturating_add(candidate.size.unwrap_or(0))
                    })
            } else {
                entry.size.unwrap_or(0)
            };
            let mut fingerprint_entries: Vec<String> = entries.iter().filter(|candidate| {
                candidate.relative_path == entry.relative_path
                    || (is_folder && !candidate.is_dir && is_parent_path(&entry.relative_path, &candidate.relative_path))
            }).map(|candidate| format!("{}\0{}\0{}\0{}", candidate.relative_path, candidate.uri,
                candidate.size.unwrap_or(0), candidate.modified_ms.unwrap_or(0))).collect();
            fingerprint_entries.sort();
            let fingerprint = sha1_smol::Sha1::from(fingerprint_entries.join("\n").as_str()).digest().to_string();
            let relative = entry.relative_path.clone();
            let launch_relative = launch_file.map(|file| {
                file.relative_path
                    .strip_prefix(&format!("{relative}/"))
                    .unwrap_or(&file.name)
                    .to_string()
            });
            out.push(SafGame {
                id: format!(
                    "source:{source_id}:saf:{}",
                    sha1_smol::Sha1::from(relative.as_str()).digest()
                ),
                relative_path: relative,
                uri: entry.uri.clone(),
                file_name: entry.name.clone(),
                platform: platform.clone(),
                size,
                is_folder,
                launch_relative,
                fingerprint,
            });
        }
    }
    out.sort_by_key(|game| title(&game.file_name, game.is_folder).to_lowercase());
    out
}

/// Index a selected SAF tree using document metadata only. The original volume is read-only.
pub async fn scan_tree(
    app: &AppHandle<Wry>,
    tree_uri: &str,
    source_id: &str,
) -> Result<Vec<SafGame>, String> {
    let entries = android_storage::list_tree(app, tree_uri).await?;
    Ok(scan_entries(source_id, &entries))
}

/// Lazily stage one ROM or complete game folder into private app storage for launch.
pub async fn stage_game(
    app: &AppHandle<Wry>,
    tree_uri: &str,
    game: &SafGame,
    destination: &Path,
) -> Result<PathBuf, String> {
    stage_game_cancellable(app, tree_uri, game, destination, None).await
}

pub async fn stage_game_cancellable(
    app: &AppHandle<Wry>, tree_uri: &str, game: &SafGame, destination: &Path, job_id: Option<&str>,
) -> Result<PathBuf, String> {
    if game.is_folder {
        android_storage::copy_directory_cancellable(app, tree_uri, &game.uri, destination, job_id).await
    } else {
        android_storage::copy_document_cancellable(app, &game.uri, destination, job_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, uri: &str, is_dir: bool, size: Option<u64>) -> SafEntry {
        let name = base(path).to_string();
        SafEntry {
            uri: uri.into(),
            document_id: path.into(),
            name,
            relative_path: path.into(),
            is_dir,
            mime_type: None,
            size,
            modified_ms: None,
        }
    }

    #[test]
    fn scans_roms_root_and_stages_multifile_launch_metadata() {
        let entries = vec![
            entry("roms", "tree:roms", true, None),
            entry("roms/SNES", "tree:snes", true, None),
            entry(
                "roms/SNES/Chrono Trigger (USA).sfc",
                "doc:chrono",
                false,
                Some(100),
            ),
            entry("roms/PSX", "tree:psx", true, None),
            entry("roms/PSX/Final Fantasy VII", "tree:ff7", true, None),
            entry(
                "roms/PSX/Final Fantasy VII/disc.bin",
                "doc:bin",
                false,
                Some(200),
            ),
            entry(
                "roms/PSX/Final Fantasy VII/disc.cue",
                "doc:cue",
                false,
                Some(10),
            ),
            entry(
                "roms/PSX/Final Fantasy VII/manual.pdf",
                "doc:manual",
                false,
                Some(5),
            ),
        ];
        let games = scan_entries("card", &entries);
        assert_eq!(games.len(), 2);
        let ff7 = games
            .iter()
            .find(|g| g.file_name == "Final Fantasy VII")
            .unwrap();
        assert_eq!(ff7.platform, "psx");
        assert_eq!(ff7.size, 210);
        assert_eq!(ff7.launch_relative.as_deref(), Some("disc.cue"));
        assert_eq!(
            ff7.id,
            format!(
                "source:card:saf:{}",
                sha1_smol::Sha1::from(ff7.relative_path.as_str()).digest()
            )
        );
        assert_eq!(
            games
                .iter()
                .find(|g| g.file_name.starts_with("Chrono"))
                .unwrap()
                .platform,
            "snes"
        );
    }

    #[test]
    fn scans_nested_roms_and_skips_hidden_and_non_games() {
        let entries = vec![
            entry("Nintendo", "tree:nintendo", true, None),
            entry("Nintendo/roms", "tree:roms", true, None),
            entry("Nintendo/roms/Mario.sfc", "doc:mario", false, Some(2)),
            entry("Nintendo/roms/notes.txt", "doc:notes", false, Some(1)),
            entry("Nintendo/._hidden.iso", "doc:hidden", false, Some(2)),
            entry("assets", "tree:assets", true, None),
        ];
        let games = scan_entries("sd", &entries);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].platform, "nintendo");
        assert_eq!(games[0].relative_path, "Nintendo/roms/Mario.sfc");
        assert_eq!(games[0].launch_relative, None);
    }

    #[test]
    fn fingerprint_changes_when_provider_metadata_changes_but_id_stays_stable() {
        let mut entries = vec![
            entry("roms", "tree:roms", true, None),
            entry("roms/SNES", "tree:snes", true, None),
            entry("roms/SNES/Mario.sfc", "doc:mario", false, Some(10)),
        ];
        let first = scan_entries("sd", &entries).remove(0);
        entries[2].size = Some(11);
        let second = scan_entries("sd", &entries).remove(0);
        assert_eq!(first.id, second.id);
        assert_ne!(first.fingerprint, second.fingerprint);
    }
}
