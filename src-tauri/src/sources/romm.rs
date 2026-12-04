//! Games from a RomM server: listed and described by the server, downloaded on demand.

use std::path::PathBuf;

use super::{Game, GameFile, RomSource};
use crate::library::Library;
use crate::romm::{self, Details, Rom};
use crate::storage::Place;

pub const ID_PREFIX: &str = "romm:";

pub struct RommSource;

pub fn game_id(rom: &Rom) -> String {
    format!("{ID_PREFIX}{}", rom.id)
}

fn cover_file(lib: &Library, rom_id: i64) -> PathBuf {
    lib.covers_dir().join(format!("{rom_id}.img"))
}

pub fn title(rom: &Rom) -> String {
    rom.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| rom.fs_name.clone())
}

fn to_game(lib: &Library, rom: &Rom) -> Game {
    let cover = cover_file(lib, rom.id);
    Game {
        id: game_id(rom),
        name: title(rom),
        platform: rom.platform_slug.clone(),
        platform_name: rom.platform_display_name.clone().unwrap_or_else(|| rom.platform_slug.clone()),
        size: rom.fs_size_bytes,
        cover: cover.is_file().then(|| cover.to_string_lossy().into_owned()),
        has_cover: rom.path_cover_small.as_deref().is_some_and(|p| !p.is_empty()),
        downloaded: lib.rom_local_path(rom).is_file(),
        deletable: true,
        last_played: rom.rom_user.as_ref().and_then(|u| u.last_played.as_deref()).and_then(romm::parse_time),
    }
}

impl RomSource for RommSource {
    async fn games(&self, lib: &Library, refresh: bool) -> Result<Vec<Game>, String> {
        if refresh {
            // Offline or the server is down: keep the list already here rather than lose it.
            if let Err(e) = lib.fetch_roms().await {
                if !lib.has_roms() && lib.saved_roms().is_none() {
                    return Err(e);
                }
            }
        }
        let roms = lib.roms().await?;
        Ok(roms.iter().map(|r| to_game(lib, r)).collect())
    }

    async fn game_file(&self, lib: &Library, id: &str) -> Result<GameFile, String> {
        lib.roms().await?;
        let rom = lib.rom(id)?;
        let path = lib.rom_local_path(&rom);
        Ok(GameFile {
            id: id.to_string(),
            title: title(&rom),
            platform: rom.platform_slug.clone(),
            sha1: rom.sha1_hash.clone().map(|h| h.to_lowercase()),
            downloaded: path.is_file(),
            save_dir: crate::saves::game_dir(&lib.folder(Place::Saves), &rom),
            path,
            ra_id: rom.ra_id(),
        })
    }

    async fn cover(&self, lib: &Library, id: &str) -> Result<Option<PathBuf>, String> {
        let rom = lib.rom(id)?;
        let file = cover_file(lib, rom.id);
        if file.is_file() {
            return Ok(Some(file));
        }
        let Some(path) = rom.path_cover_large.or(rom.path_cover_small).filter(|p| !p.is_empty()) else {
            return Ok(None);
        };
        let auth = lib.romm_auth().await?;
        let bytes = romm::get(&auth, &path).await?.bytes().await.map_err(|e| e.to_string())?;
        super::artwork::store(&file, &bytes).await?;
        Ok(Some(file))
    }

    async fn details(&self, lib: &Library, id: &str) -> Result<Details, String> {
        let rom = lib.rom(id)?;
        let auth = lib.romm_auth().await?;
        romm::details(&auth, rom.id).await
    }
}
