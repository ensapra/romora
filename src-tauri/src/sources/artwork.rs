//! Covers for folder games, without RomM:
//!
//! 1. An image next to the game with the same name (`Chrono Trigger (USA).png`), or inside a
//!    multi-file game's folder (`cover.png`, or named like the folder). Always used.
//! 2. Box art from libretro-thumbnails, looked up by console and file name (No-Intro / Redump
//!    names match best). Off by default: Settings › Library › "Find artwork online".
//!
//! Either way the image is copied into Romora's cache; the games folder is only read.

use std::path::{Path, PathBuf};

use super::folder::{main_file, Entry};
use crate::library::Library;
use crate::platforms;

const THUMBNAILS: &str = "https://thumbnails.libretro.com/";
const IMAGES: &[&str] = &["png", "jpg", "jpeg", "webp"];
/// Box art is small; anything bigger than this is not what we asked for.
const MAX_BYTES: usize = 8 * 1024 * 1024;

fn key(id: &str) -> String {
    format!("local-{}", sha1_smol::Sha1::from(id).digest())
}

fn cache_file(lib: &Library, id: &str) -> PathBuf {
    lib.covers_dir().join(format!("{}.img", key(id)))
}

/// Marks a game libretro has no box art for, so we don't ask again.
fn miss_file(lib: &Library, id: &str) -> PathBuf {
    lib.covers_dir().join(format!("{}.none", key(id)))
}

/// The cover already in the cache, if any.
pub fn cached(lib: &Library, id: &str) -> Option<PathBuf> {
    let f = cache_file(lib, id);
    f.is_file().then_some(f)
}

fn image_named(dir: &Path, stem: &str) -> Option<PathBuf> {
    IMAGES.iter().map(|ext| dir.join(format!("{stem}.{ext}"))).find(|p| p.is_file())
}

/// An image the player keeps next to the game.
pub fn beside(entry: &Entry) -> Option<PathBuf> {
    if entry.is_folder {
        ["cover", "boxart", "folder", entry.file_name.as_str()].iter().find_map(|stem| image_named(&entry.path, stem))
    } else {
        let stem = Path::new(&entry.file_name).file_stem()?.to_string_lossy().into_owned();
        image_named(entry.path.parent()?, &stem)
    }
}

/// Whether an online lookup is worth trying: libretro knows the console and we have not
/// already been told it has nothing.
pub fn may_have_thumbnail(lib: &Library, entry: &Entry) -> bool {
    platforms::libretro_system(&entry.platform).is_some() && !miss_file(lib, &entry.id).exists()
}

/// libretro-thumbnails replaces these characters in file names with `_`.
fn thumbnail_name(name: &str) -> String {
    name.chars().map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c }).collect()
}

/// Names to try, best first: the file (or folder) name, then a multi-file game's main file.
fn candidate_names(entry: &Entry) -> Vec<String> {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned());
    let mut out = Vec::new();
    if entry.is_folder {
        out.push(entry.file_name.clone());
        if let Some(s) = main_file(&entry.path).as_deref().and_then(stem) {
            out.push(s.replace(" (Disc 1)", ""));
            out.push(s);
        }
    } else if let Some(s) = stem(Path::new(&entry.file_name)) {
        out.push(s);
    }
    out.dedup();
    out
}

pub fn thumbnail_url(system: &str, name: &str) -> Option<reqwest::Url> {
    let mut url = reqwest::Url::parse(THUMBNAILS).ok()?;
    url.path_segments_mut().ok()?.pop_if_empty().push(system).push("Named_Boxarts").push(&format!("{}.png", thumbnail_name(name)));
    Some(url)
}

/// Writes a cover into the cache.
pub async fn store(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = file.parent().ok_or("bad cover path")?;
    tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    let tmp = file.with_extension("part");
    tokio::fs::write(&tmp, bytes).await.map_err(|e| e.to_string())?;
    tokio::fs::rename(&tmp, file).await.map_err(|e| e.to_string())
}

/// Downloads one picture: `None` when the server has none (404), or sends something that is
/// not a picture or is far too big for one.
pub async fn fetch_image(client: &reqwest::Client, url: reqwest::Url) -> Result<Option<Vec<u8>>, String> {
    let res = client.get(url).send().await.map_err(|e| e.to_string())?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let res = res.error_for_status().map_err(|e| e.to_string())?;
    let is_image = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.starts_with("image/"));
    if !is_image || res.content_length().is_some_and(|n| n as usize > MAX_BYTES) {
        return Ok(None);
    }
    let bytes = res.bytes().await.map_err(|e| e.to_string())?;
    Ok((!bytes.is_empty() && bytes.len() <= MAX_BYTES).then(|| bytes.to_vec()))
}

async fn fetch_thumbnail(system: &str, names: &[String]) -> Result<Option<Vec<u8>>, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Romora/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    for name in names {
        let Some(url) = thumbnail_url(system, name) else { continue };
        if let Some(bytes) = fetch_image(&client, url).await? {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

/// The folder game's cover, put into the cache if it was not there yet.
pub async fn cover(lib: &Library, entry: &Entry) -> Result<Option<PathBuf>, String> {
    let file = cache_file(lib, &entry.id);
    if let Some(local) = beside(entry) {
        // Re-copy when the player swapped the picture.
        let newer = |a: &Path, b: &Path| match (a.metadata().and_then(|m| m.modified()), b.metadata().and_then(|m| m.modified())) {
            (Ok(x), Ok(y)) => x > y,
            _ => true,
        };
        if !file.is_file() || newer(&local, &file) {
            let bytes = tokio::fs::read(&local).await.map_err(|e| e.to_string())?;
            store(&file, &bytes).await?;
        }
        return Ok(Some(file));
    }
    if file.is_file() {
        return Ok(Some(file));
    }
    if !lib.settings().folder_artwork || !may_have_thumbnail(lib, entry) {
        return Ok(None);
    }
    let system = platforms::libretro_system(&entry.platform).unwrap_or_default();
    match fetch_thumbnail(system, &candidate_names(entry)).await? {
        Some(bytes) => {
            store(&file, &bytes).await?;
            Ok(Some(file))
        }
        None => {
            store(&miss_file(lib, &entry.id), b"").await?;
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_libretro_urls() {
        let url = thumbnail_url("Nintendo - Super Nintendo Entertainment System", "Chrono Trigger (USA)").unwrap();
        assert_eq!(
            url.as_str(),
            "https://thumbnails.libretro.com/Nintendo%20-%20Super%20Nintendo%20Entertainment%20System/Named_Boxarts/Chrono%20Trigger%20(USA).png"
        );
        let odd = thumbnail_url("Sony - PlayStation", "Tom & Jerry: Fists/Fury?").unwrap();
        assert!(odd.as_str().ends_with("/Named_Boxarts/Tom%20_%20Jerry_%20Fists_Fury_.png"), "{odd}");
    }

    #[test]
    fn finds_pictures_next_to_games() {
        let dir = std::env::temp_dir().join(format!("romora-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("FF7")).unwrap();
        for f in ["Zelda (USA).sfc", "Zelda (USA).jpg", "Mario.sfc", "FF7/FF7.cue", "FF7/cover.png"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let entry = |name: &str, is_folder| Entry {
            id: String::new(),
            path: dir.join(name),
            file_name: name.into(),
            is_folder,
            platform: "snes".into(),
        };
        assert_eq!(beside(&entry("Zelda (USA).sfc", false)), Some(dir.join("Zelda (USA).jpg")));
        assert_eq!(beside(&entry("Mario.sfc", false)), None);
        assert_eq!(beside(&entry("FF7", true)), Some(dir.join("FF7/cover.png")));
        assert_eq!(candidate_names(&entry("FF7", true)), ["FF7"]);
        std::fs::remove_dir_all(dir).ok();
    }
}
