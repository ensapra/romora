//! Games from a RomM server: listed and described by the server, downloaded on demand.

use std::path::PathBuf;

use super::{Game, GameFile, RomSource};
use crate::config::RommAuth;
use crate::library::Library;
use crate::romm::{self, Details, Rom};
use crate::storage::Place;

pub const ID_PREFIX: &str = "romm:";

pub struct RommSource {
    pub id: String,
    pub legacy_ids: bool,
}

impl RommSource {
    pub fn new(id: String, legacy_ids: bool) -> Self { Self { id, legacy_ids } }

    fn game_id(&self, rom: &Rom) -> String {
        if self.legacy_ids { format!("{ID_PREFIX}{}", rom.id) }
        else { format!("source:{}:{ID_PREFIX}{}", self.id, rom.id) }
    }

    fn rom<'a>(&self, lib: &'a Library, id: &str) -> Result<Rom, String> {
        lib.rom_for_source(&self.id, id)
    }

    /// Only the first source's saves sync; another server's games have numbers of their own.
    fn played(&self, lib: &Library) -> crate::saves::Played {
        if self.legacy_ids { crate::saves::Played::load(&lib.folder(Place::Saves)) } else { Default::default() }
    }

    async fn fresh_auth(&self, lib: &Library) -> Result<RommAuth, String> { lib.romm_auth_for_source(&self.id).await }

    pub async fn picture(&self, lib: &Library, path: &str) -> Result<String, String> {
        let auth = self.fresh_auth(lib).await?;
        romm::picture_data_url(&auth, path).await
    }
}

/// The game's name: RomM's (IGDB's when it matched the game), else its file name without the
/// extension and tags, the way folder games are named.
pub fn title(rom: &Rom) -> String {
    rom.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| super::layout::title_from_file(&rom.fs_name, rom.has_multiple_files))
}

fn artwork_names(rom: &Rom) -> Vec<String> {
    let stem = std::path::Path::new(&rom.fs_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| rom.fs_name.clone());
    let mut names = vec![stem, title(rom)];
    names.dedup();
    names
}

fn to_game(source: &RommSource, lib: &Library, played: &crate::saves::Played, rom: &Rom) -> Game {
    let id = source.game_id(rom);
    let cover = lib.cached_artwork(&id);
    let has_cover = cover.is_some()
        || rom.path_cover_large.as_deref().is_some_and(|p| !p.is_empty())
        || rom.path_cover_small.as_deref().is_some_and(|p| !p.is_empty())
        || (lib.settings().artwork().online && crate::addons::pictures::covers_known(&rom.platform_slug));
    Game {
        id: id.clone(),
        name: title(rom),
        platform: rom.platform_slug.clone(),
        platform_name: rom.platform_display_name.clone().unwrap_or_else(|| rom.platform_slug.clone()),
        igdb: rom.igdb_id(),
        size: rom.fs_size_bytes,
        cover: cover.map(|p| p.to_string_lossy().into_owned()),
        has_cover,
        downloaded: lib.source_rom_local_path(&source.id, rom).is_file(),
        deletable: true,
        last_played: played.of(rom.id, rom.rom_user.as_ref().and_then(|u| u.last_played.as_deref())),
        save_only: false,
    }
}

impl RomSource for RommSource {
    async fn games(&self, lib: &Library, refresh: bool) -> Result<Vec<Game>, String> {
        let roms = lib.roms_for_source(&self.id, refresh).await?;
        let played = self.played(lib);
        Ok(roms.iter().map(|r| to_game(self, lib, &played, r)).collect())
    }

    async fn game_file(&self, lib: &Library, id: &str) -> Result<GameFile, String> {
        let roms = lib.roms_for_source(&self.id, false).await?;
        let _ = roms;
        let rom = self.rom(lib, id)?;
        let path = lib.source_rom_local_path(&self.id, &rom);
        let save_dir = if self.legacy_ids { crate::saves::game_dir(&lib.folder(Place::Saves), &rom) }
            else { lib.folder(Place::Saves).join("sources").join(crate::library::sanitize(&self.id)).join(crate::library::sanitize(&rom.platform_slug)).join(crate::sources::save_folder_name(&rom.fs_name, rom.has_multiple_files)) };
        Ok(GameFile {
            id: id.to_string(),
            title: title(&rom),
            platform: rom.platform_slug.clone(),
            sha1: rom.sha1_hash.clone().map(|h| h.to_lowercase()),
            downloaded: path.is_file(),
            save_dir,
            path,
            ra_id: rom.ra_id(),
            igdb: rom.igdb_id(),
        })
    }

    async fn cover(&self, lib: &Library, id: &str, size: super::artwork::ArtSize) -> Result<Option<PathBuf>, String> {
        let rom = self.rom(lib, id)?;
        let order = lib.artwork_order(id);
        for provider in order {
            let found = match provider {
                crate::settings::ArtworkSource::Romm => {
                    let has_art = [&rom.path_cover_small, &rom.path_cover_large].iter().any(|p| p.as_deref().is_some_and(|p| !p.is_empty()));
                    if super::artwork::cached_from(lib, id, provider, size).is_none()
                        && super::artwork::provider_missed_recently(lib, id, provider) { None }
                    else if !has_art {
                        let _ = super::artwork::record_miss(lib, id, provider).await;
                        None
                    } else {
                        super::artwork::romm_cover(lib, id, &self.id, &rom, size).await
                    }
                }
                crate::settings::ArtworkSource::Online => {
                    let names = artwork_names(&rom);
                    super::artwork::online_cover_named(lib, id, &rom.platform_slug, &names, Some(&lib.source_rom_local_path(&self.id, &rom))).await.ok().flatten()
                }
            };
            if found.is_some() { return Ok(found); }
        }
        Ok(None)
    }

    async fn details(&self, lib: &Library, id: &str) -> Result<Details, String> {
        let rom = self.rom(lib, id)?;
        let auth = self.fresh_auth(lib).await?;
        let mut details = romm::details(&auth, rom.id).await?;
        let played = self.played(lib);
        details.last_played = played.of(rom.id, details.last_played.as_deref()).map(crate::launcher::iso);
        Ok(details)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom() -> Rom {
        Rom { id: 7, name: None, fs_name: "game.sfc".into(), platform_slug: "snes".into(), platform_display_name: None, fs_size_bytes: 1,
            path_cover_small: None, path_cover_large: None, has_multiple_files: false, sha1_hash: None, ra_id: None, igdb_id: None, rom_user: None }
    }

    #[test]
    fn server_games_have_distinct_ids_while_legacy_ids_stay_stable() {
        let a = RommSource::new("server-a".into(), false);
        let b = RommSource::new("server-b".into(), false);
        let legacy = RommSource::new("legacy".into(), true);
        assert_eq!(a.game_id(&rom()), "source:server-a:romm:7");
        assert_ne!(a.game_id(&rom()), b.game_id(&rom()));
        assert_eq!(legacy.game_id(&rom()), "romm:7");
    }

    #[test]
    fn libretro_lookup_uses_extensionless_name_first() {
        let mut game = rom();
        game.fs_name = "Chrono Trigger (USA).sfc".into();
        game.name = Some("Chrono Trigger".into());
        assert_eq!(artwork_names(&game), ["Chrono Trigger (USA)", "Chrono Trigger"]);
    }
}
