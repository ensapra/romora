//! Covers for folder games, without RomM:
//!
//! 1. An image next to the game with the same name (`Chrono Trigger (USA).png`), or inside a
//!    multi-file game's folder (`cover.png`, or named like the folder). Always used.
//! 2. Box art looked up online by the covers Addons in use (Settings › Addons), by console and
//!    file name (No-Intro / Redump names match best).
//!
//! Either way the image is copied into Romora's cache; the games folder is only read.

use std::{path::{Path, PathBuf}, sync::OnceLock, time::{Duration, SystemTime}};

use super::folder::{main_file, Entry};
use crate::{library::Library, settings::ArtworkSource};

const IMAGES: &[&str] = &["png", "jpg", "jpeg", "webp"];
/// Box art is small; anything bigger than this is not what we asked for.
const MAX_BYTES: usize = 8 * 1024 * 1024;
/// A miss is retried after two weeks so newly added thumbnails can appear without a manual reset.
const MISS_TTL: Duration = Duration::from_secs(14 * 24 * 60 * 60);
static ONLINE_FETCHES: OnceLock<tokio::sync::Semaphore> = OnceLock::new();

fn source_name(source: ArtworkSource) -> &'static str {
    match source { ArtworkSource::Local => "local", ArtworkSource::Romm => "romm", ArtworkSource::Online => "online" }
}

fn key(id: &str, source: ArtworkSource) -> String {
    format!("{}-{}", source_name(source), sha1_smol::Sha1::from(id).digest())
}

fn custom_key(id: &str) -> String {
    format!("custom-{}", sha1_smol::Sha1::from(id).digest())
}

/// A provider's cache. Each provider has an independent key, so priority changes cannot reuse
/// another provider's image. IDs themselves include the stable library/source identity.
pub fn cache_file(lib: &Library, id: &str, source: ArtworkSource) -> PathBuf {
    lib.covers_dir().join(format!("{}.img", key(id, source)))
}

/// How big a view shows a cover. RomM keeps a small thumbnail and a large cover per game, so
/// grid cards download only the thumbnail and the info panel the large one. Other providers
/// offer one size, cached once for both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtSize {
    #[default]
    Small,
    Large,
}

/// A provider's cache file for one size. Only RomM has a separate small file.
pub fn sized_cache_file(lib: &Library, id: &str, source: ArtworkSource, size: ArtSize) -> PathBuf {
    match (source, size) {
        (ArtworkSource::Romm, ArtSize::Small) => lib.covers_dir().join(format!("{}-small.img", key(id, source))),
        _ => cache_file(lib, id, source),
    }
}

/// A provider's cached cover, the wanted size first, else the other size.
pub fn cached_from(lib: &Library, id: &str, source: ArtworkSource, size: ArtSize) -> Option<PathBuf> {
    let other = match size { ArtSize::Small => ArtSize::Large, ArtSize::Large => ArtSize::Small };
    [size, other].into_iter().map(|s| sized_cache_file(lib, id, source, s)).find(|f| f.is_file())
}

pub fn custom_cache_file(lib: &Library, id: &str) -> PathBuf {
    lib.covers_dir().join(format!("{}.img", custom_key(id)))
}

fn miss_file(lib: &Library, id: &str, source: ArtworkSource) -> PathBuf {
    // Online misses from before lookups also tried the game's title (and skipped a server
    // that didn't answer) don't count: those games are looked up again.
    let round = if source == ArtworkSource::Online { "-2" } else { "" };
    lib.covers_dir().join(format!("{}{round}.none", key(id, source)))
}

pub(crate) fn miss_is_fresh(file: &Path) -> bool {
    file.metadata().and_then(|m| m.modified()).ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .is_some_and(|age| age < MISS_TTL)
}

/// The cover already in the cache, if any.
pub fn cached(lib: &Library, id: &str) -> Option<PathBuf> {
    // A player-picked cover always wins. Otherwise follow the current configured provider order.
    let custom = custom_cache_file(lib, id);
    let order = lib.settings().artwork().order;
    select_cover(custom.is_file().then_some(custom), &order, |source| cached_from(lib, id, source, ArtSize::Small))
}

fn select_cover<T>(custom: Option<T>, order: &[ArtworkSource], mut cached: impl FnMut(ArtworkSource) -> Option<T>) -> Option<T> {
    custom.or_else(|| order.iter().copied().find_map(|source| cached(source)))
}

/// Resolve the first available provider according to the player's configured order.
pub fn first_available_source(order: &[ArtworkSource], mut available: impl FnMut(ArtworkSource) -> bool) -> Option<ArtworkSource> {
    order.iter().copied().find(|source| available(*source))
}

/// Remove automatic covers and failure markers so refresh retries all configured providers.
/// Custom artwork lives in a separate `custom` cache and is deliberately kept.
pub fn clear_automatic_cache(lib: &Library, id: &str) {
    for source in [ArtworkSource::Local, ArtworkSource::Romm, ArtworkSource::Online] {
        for size in [ArtSize::Small, ArtSize::Large] {
            let _ = std::fs::remove_file(sized_cache_file(lib, id, source, size));
        }
        let _ = std::fs::remove_file(miss_file(lib, id, source));
    }
}

/// Empties Romora's artwork cache: every automatic cover and "nothing found" marker, so covers
/// are fetched again with the current settings, plus cached port art. Player-picked covers
/// (`custom-*`) stay, and only plain image/marker files inside Romora's own covers folder are
/// touched, never the games folder, subfolders or links.
/// Returns the bytes freed.
pub fn clear_cache(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let mut freed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = matches!(path.extension().and_then(|e| e.to_str()), Some("img" | "none" | "part" | "source" | "png" | "jpg" | "jpeg" | "webp"));
        if name.starts_with("custom-") || !ours { continue; }
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if meta.is_file() && std::fs::remove_file(&path).is_ok() {
            freed += meta.len();
        }
    }
    freed
}

/// Whether an automatic provider should be attempted after a prior miss.
pub fn provider_missed_recently(lib: &Library, id: &str, source: ArtworkSource) -> bool {
    let file = miss_file(lib, id, source);
    if miss_is_fresh(&file) { true } else {
        if file.exists() { let _ = std::fs::remove_file(file); }
        false
    }
}

/// Record an unsuccessful provider lookup for the retry TTL.
pub async fn record_miss(lib: &Library, id: &str, source: ArtworkSource) -> Result<(), String> {
    store(&miss_file(lib, id, source), b"").await
}

pub(crate) fn valid_image(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_BYTES && (
        bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || (bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
    )
}

/// Read a provider response as a bounded image. Used by all network artwork sources so a
/// misleading Content-Length or Content-Type cannot bypass the size and format checks.
pub async fn read_image_response(response: reqwest::Response) -> Result<Vec<u8>, String> {
    let mut response = response.error_for_status().map_err(|e| e.to_string())?;
    if response.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        return Err("Artwork exceeds the 8 MB limit.".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len().saturating_add(chunk.len()) > MAX_BYTES {
            return Err("Artwork exceeds the 8 MB limit.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if !valid_image(&bytes) {
        return Err("Artwork must be a supported PNG, JPEG, or WebP image.".into());
    }
    Ok(bytes)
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

/// Whether an online lookup is worth trying: a covers Addon knows the console and has not
/// already said it has nothing.
pub fn may_have_thumbnail(lib: &Library, entry: &Entry) -> bool {
    crate::addons::pictures::covers_known(&entry.platform)
        && !provider_missed_recently(lib, &entry.id, ArtworkSource::Online)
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

/// Writes a cover into the cache.
pub async fn store(file: &Path, bytes: &[u8]) -> Result<(), String> {
    if !bytes.is_empty() && !valid_image(bytes) {
        return Err("Artwork must be a supported image smaller than 8 MB.".into());
    }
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

/// Where the covers Addons say to look: first by the dump names, then by the game's title
/// (its names without region and other tags), which they turn into likely dump names, so
/// files that aren't named exactly like No-Intro / Redump still find their box art.
fn online_urls(platform: &str, names: &[String]) -> Vec<String> {
    let query = |names: Vec<String>, title: Option<String>| crate::addons::pictures::CoverQuery { console: platform.to_string(), names, title, ..Default::default() };
    let mut urls: Vec<String> = crate::addons::pictures::cover_urls(&query(names.to_vec(), None)).into_iter().map(|(_, u)| u).collect();
    let mut titles: Vec<String> = names.iter().map(|n| super::layout::title_from_file(n, true)).collect();
    titles.dedup();
    for title in titles {
        for (_, u) in crate::addons::pictures::cover_urls(&query(Vec::new(), Some(title))) {
            if !urls.contains(&u) {
                urls.push(u);
            }
        }
    }
    urls
}

/// The first picture the covers Addons point at that is really there. A place that doesn't
/// answer (a server that turns some players away, a timeout) is skipped for the next one,
/// usually a mirror. `Err` only when no place answered at all, so a miss isn't remembered
/// while offline.
async fn fetch_online(platform: &str, names: &[String]) -> Result<Option<Vec<u8>>, String> {
    let urls = online_urls(platform, names);
    if urls.is_empty() {
        return Ok(None);
    }
    let _permit = ONLINE_FETCHES.get_or_init(|| tokio::sync::Semaphore::new(4)).acquire().await.map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .user_agent(crate::http::USER_AGENT)
        .connect_timeout(std::time::Duration::from_secs(6))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let mut answered = false;
    let mut last_error = String::new();
    // Hosts that didn't answer are not asked again for this game.
    let mut down: Vec<String> = Vec::new();
    let mut urls: std::collections::VecDeque<String> = urls.into();
    while let Some(url) = urls.pop_front() {
        // A covers Addon's lookup: its search's pictures are tried next, in its place.
        match crate::addons::pictures::found(&url).await {
            Some(Ok(found)) => {
                answered = true;
                found.into_iter().rev().for_each(|u| urls.push_front(u));
                continue;
            }
            Some(Err(e)) => {
                log::debug!("Cover search failed: {e}");
                last_error = e;
                continue;
            }
            None => {}
        }
        let Ok(url) = reqwest::Url::parse(&url) else { continue };
        let host = url.host_str().unwrap_or_default().to_string();
        if down.contains(&host) {
            continue;
        }
        match fetch_image(&client, url).await {
            Ok(Some(bytes)) if valid_image(&bytes) => return Ok(Some(bytes)),
            Ok(_) => answered = true,
            Err(e) => {
                log::debug!("Cover lookup on {host} failed: {e}");
                last_error = e;
                down.push(host);
            }
        }
    }
    if answered { Ok(None) } else { Err(last_error) }
}

/// A folder-local image, put into its provider-specific cache when it changes.
pub async fn local_cover(lib: &Library, entry: &Entry) -> Result<Option<PathBuf>, String> {
    let file = cache_file(lib, &entry.id, ArtworkSource::Local);
    if let Some(local) = beside(entry) {
        // Re-copy when the player swapped the picture.
        let newer = |a: &Path, b: &Path| match (a.metadata().and_then(|m| m.modified()), b.metadata().and_then(|m| m.modified())) {
            (Ok(x), Ok(y)) => x > y,
            _ => true,
        };
        if !file.is_file() || newer(&local, &file) {
            let bytes = tokio::fs::read(&local).await.map_err(|e| e.to_string())?;
            if !valid_image(&bytes) { return Ok(None); }
            store(&file, &bytes).await?;
        }
        return Ok(Some(file));
    }
    if file.is_file() {
        return Ok(Some(file));
    }
    Ok(None)
}

/// A cover found online by the covers Addons, cached separately from local box art.
pub async fn online_cover(lib: &Library, entry: &Entry) -> Result<Option<PathBuf>, String> {
    let names = candidate_names(entry);
    online_cover_named(lib, &entry.id, &entry.platform, &names).await
}

/// Look up and cache an online cover for a game from any source (including RomM games).
pub async fn online_cover_named(lib: &Library, id: &str, platform: &str, names: &[String]) -> Result<Option<PathBuf>, String> {
    let file = cache_file(lib, id, ArtworkSource::Online);
    if file.is_file() { return Ok(Some(file)); }
    if !crate::addons::pictures::covers_known(platform) || provider_missed_recently(lib, id, ArtworkSource::Online) {
        return Ok(None);
    }
    match fetch_online(platform, names).await? {
        Some(bytes) => {
            store(&file, &bytes).await?;
            Ok(Some(file))
        }
        None => {
            record_miss(lib, id, ArtworkSource::Online).await?;
            Ok(None)
        }
    }
}

/// RomM's cover for game `id`, from `rom` on the RomM source `source_id`, at the wanted size.
/// A small view reuses a large cover already cached; a large view falls back to the cached small
/// one when the large one cannot be fetched (offline, or the server has only a thumbnail).
pub async fn romm_cover(lib: &Library, id: &str, source_id: &str, rom: &crate::romm::Rom, size: ArtSize) -> Option<PathBuf> {
    let target = sized_cache_file(lib, id, ArtworkSource::Romm, size);
    if target.is_file() { return Some(target); }
    let fallback = cached_from(lib, id, ArtworkSource::Romm, size);
    if size == ArtSize::Small && fallback.is_some() { return fallback; }
    // RomM is the player's own server, so its covers never wait for a covers Addon.
    let some = |p: &Option<String>| p.clone().filter(|p| !p.is_empty());
    let (small, large) = (some(&rom.path_cover_small), some(&rom.path_cover_large));
    let path = match size { ArtSize::Small => small.or(large), ArtSize::Large => large.or(small) };
    let Some(path) = path else { return fallback };
    let fetched = async {
        let auth = lib.romm_auth_for_source(source_id).await.ok()?;
        let response = crate::romm::get_bounded(&auth, &path).await.ok()?;
        let bytes = read_image_response(response).await.ok()?;
        store(&target, &bytes).await.ok()
    };
    match fetched.await { Some(()) => Some(target), None => fallback }
}

/// Folder artwork for older callers: in the player's order, local art and online covers.
pub async fn cover(lib: &Library, entry: &Entry) -> Result<Option<PathBuf>, String> {
    let order = lib.settings().artwork().order;
    for source in order {
        let candidate = match source {
            ArtworkSource::Local => local_cover(lib, entry).await?,
            ArtworkSource::Online => online_cover(lib, entry).await?,
            ArtworkSource::Romm => None,
        };
        if candidate.is_some() { return Ok(candidate); }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    #[test]
    fn provider_order_falls_back_and_cache_keys_are_namespaced() {
        let order = [ArtworkSource::Romm, ArtworkSource::Local, ArtworkSource::Online];
        assert_eq!(first_available_source(&order, |source| source == ArtworkSource::Local), Some(ArtworkSource::Local));
        assert_eq!(first_available_source(&order, |_| false), None);
        assert_ne!(key("romm:library-a:42", ArtworkSource::Romm), key("romm:library-a:42", ArtworkSource::Online));
        assert_ne!(key("romm:server-a:42", ArtworkSource::Romm), key("romm:server-b:42", ArtworkSource::Romm));
        assert_ne!(key("romm:library-a:42", ArtworkSource::Local), custom_key("romm:library-a:42"));
        assert_eq!(select_cover(Some("player"), &order, |_| Some("automatic")), Some("player"));
        assert_eq!(select_cover(None, &order, |source| (source == ArtworkSource::Local).then_some("local")), Some("local"));
    }

    #[test]
    fn clearing_the_cache_keeps_custom_covers_and_other_files() {
        let dir = std::env::temp_dir().join(format!("romora-art-clear-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for f in ["romm-a.img", "romm-a-small.img", "online-b.none", "custom-c.img", "notes.txt", "sub/romm-d.img", "port-x-1234.png"] {
            std::fs::write(dir.join(f), b"1234").unwrap();
        }
        assert_eq!(clear_cache(&dir), 16);
        for gone in ["romm-a.img", "romm-a-small.img", "online-b.none", "port-x-1234.png"] { assert!(!dir.join(gone).exists(), "{gone}"); }
        for kept in ["custom-c.img", "notes.txt", "sub/romm-d.img"] { assert!(dir.join(kept).exists(), "{kept}"); }
        assert_eq!(clear_cache(&dir.join("missing")), 0);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn missing_artwork_expires_after_ttl() {
        let dir = std::env::temp_dir().join(format!("romora-art-miss-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fresh = dir.join("fresh.none");
        let expired = dir.join("expired.none");
        std::fs::write(&fresh, b"").unwrap();
        std::fs::write(&expired, b"").unwrap();
        let old_time = SystemTime::now() - MISS_TTL - Duration::from_secs(5);
        std::fs::OpenOptions::new().write(true).open(&expired).unwrap().set_times(std::fs::FileTimes::new().set_modified(old_time)).unwrap();
        assert!(miss_is_fresh(&fresh));
        assert!(!miss_is_fresh(&expired));
        std::fs::remove_dir_all(dir).ok();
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
