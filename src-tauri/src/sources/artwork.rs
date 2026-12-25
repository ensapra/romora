//! Covers found online for games RomM has none for, by the covers Addons in use (Settings ›
//! Addons) and SteamGridDB once its key is set. Looked up by console and, in this order:
//!
//! 1. the file name (No-Intro / Redump names match best);
//! 2. the name the disc's own code has ([`super::disc_names`]);
//! 3. the game's title.
//!
//! The image is kept in Romora's cache; the games folder is only read.

use std::{path::{Path, PathBuf}, sync::OnceLock, time::{Duration, SystemTime}};

use super::folder::{main_file, Entry};
use crate::{library::Library, settings::ArtworkSource};

/// Box art is small; anything bigger than this is not what we asked for.
const MAX_BYTES: usize = 8 * 1024 * 1024;
/// A miss is retried after two weeks so newly added thumbnails can appear without a manual reset.
const MISS_TTL: Duration = Duration::from_secs(14 * 24 * 60 * 60);
static ONLINE_FETCHES: OnceLock<tokio::sync::Semaphore> = OnceLock::new();

fn source_name(source: ArtworkSource) -> &'static str {
    match source { ArtworkSource::Romm => "romm", ArtworkSource::Online => "online" }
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
    // Online misses from before lookups tried the disc's code and the game's region don't count:
    // those games are looked up again. So are they once SteamGridDB is set up.
    let round = match source {
        ArtworkSource::Online if crate::addons::wallpapers::gives_covers() => "-3-steamgriddb",
        ArtworkSource::Online => "-3",
        ArtworkSource::Romm => "",
    };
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

/// Where the covers Addons say to look for games named like dumps.
fn dump_urls(platform: &str, names: &[String]) -> Vec<String> {
    let q = crate::addons::pictures::CoverQuery { console: platform.to_string(), names: names.to_vec(), ..Default::default() };
    crate::addons::pictures::cover_urls(&q).into_iter().map(|(_, u)| u).collect()
}

/// Where to look for a game by its title (its names without region and other tags), which the
/// Addons turn into likely dump names or search for.
fn title_urls(platform: &str, names: &[String]) -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    for title in names.iter().map(|n| super::layout::title_from_file(n, true)) {
        if !titles.contains(&title) {
            titles.push(title);
        }
    }
    let query = |title| crate::addons::pictures::CoverQuery { console: platform.to_string(), title: Some(title), ..Default::default() };
    titles.into_iter().flat_map(|t| crate::addons::pictures::cover_urls(&query(t))).map(|(_, u)| u).collect()
}

/// One game's online lookup, over the places it is tried in.
struct Lookup {
    client: reqwest::Client,
    /// Some place answered, so finding nothing is an answer.
    answered: bool,
    /// A search failed (offline, a key turned down, too many requests): it may find the game later.
    search_failed: bool,
    last_error: String,
    /// Hosts that didn't answer are not asked again for this game.
    down: Vec<String>,
    tried: std::collections::HashSet<String>,
}

impl Lookup {
    fn new() -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .user_agent(crate::http::USER_AGENT)
            .connect_timeout(std::time::Duration::from_secs(6))
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { client, answered: false, search_failed: false, last_error: String::new(), down: Vec::new(), tried: Default::default() })
    }

    /// The first picture at `urls` that is really there. A place that doesn't answer (a server
    /// that turns some players away, a timeout) is skipped for the next one, usually a mirror.
    async fn first(&mut self, urls: Vec<String>) -> Option<Vec<u8>> {
        let mut urls: std::collections::VecDeque<String> = urls.into();
        while let Some(url) = urls.pop_front() {
            if !self.tried.insert(url.clone()) {
                continue;
            }
            // A lookup in a searched source: the pictures it finds are tried next, in its place.
            match crate::addons::pictures::found(&url).await {
                Some(Ok(found)) => {
                    self.answered = true;
                    found.into_iter().rev().for_each(|u| urls.push_front(u));
                    continue;
                }
                Some(Err(e)) => {
                    log::debug!("Cover search failed: {e}");
                    self.search_failed = true;
                    self.last_error = e;
                    continue;
                }
                None => {}
            }
            let Ok(url) = reqwest::Url::parse(&url) else { continue };
            let host = url.host_str().unwrap_or_default().to_string();
            if self.down.contains(&host) {
                continue;
            }
            match fetch_image(&self.client, url).await {
                Ok(Some(bytes)) if valid_image(&bytes) => return Some(bytes),
                Ok(_) => self.answered = true,
                Err(e) => {
                    log::debug!("Cover lookup on {host} failed: {e}");
                    self.last_error = e;
                    self.down.push(host);
                }
            }
        }
        None
    }

    /// Whether nothing found is worth remembering: every search worked and some place answered.
    fn missed(self) -> Result<Option<Vec<u8>>, String> {
        if self.search_failed || (!self.answered && !self.last_error.is_empty()) { Err(self.last_error) } else { Ok(None) }
    }
}

/// Looks for a game's cover by its file names, then the name its disc's code has, then its
/// title. `Err` when a source couldn't be asked, so a miss isn't remembered.
async fn fetch_online(lib: &Library, platform: &str, names: &[String], path: Option<&Path>) -> Result<Option<Vec<u8>>, String> {
    let _permit = ONLINE_FETCHES.get_or_init(|| tokio::sync::Semaphore::new(4)).acquire().await.map_err(|e| e.to_string())?;
    let mut lookup = Lookup::new()?;
    if let Some(found) = lookup.first(dump_urls(platform, names)).await {
        return Ok(Some(found));
    }
    let mut known = super::disc_names::of_game(lib, platform, names, path).await;
    if let Some(found) = lookup.first(dump_urls(platform, &known)).await {
        return Ok(Some(found));
    }
    // A file named only by its code has no title of its own.
    known.extend(names.iter().filter(|n| !super::disc_names::is_only_a_code(platform, n)).cloned());
    if let Some(found) = lookup.first(title_urls(platform, &known)).await {
        return Ok(Some(found));
    }
    lookup.missed()
}

/// A cover found online by the covers Addons, cached separately from local box art.
pub async fn online_cover(lib: &Library, entry: &Entry) -> Result<Option<PathBuf>, String> {
    let names = candidate_names(entry);
    let path = if entry.is_folder { main_file(&entry.path) } else { Some(entry.path.clone()) };
    online_cover_named(lib, &entry.id, &entry.platform, &names, path.as_deref()).await
}

/// Look up and cache an online cover for a game from any source (including RomM games). `path` is
/// the game's file, if it is on this device: a disc is named by the code on it.
pub async fn online_cover_named(lib: &Library, id: &str, platform: &str, names: &[String], path: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let file = cache_file(lib, id, ArtworkSource::Online);
    if file.is_file() { return Ok(Some(file)); }
    if !crate::addons::pictures::covers_known(platform) || provider_missed_recently(lib, id, ArtworkSource::Online) {
        return Ok(None);
    }
    match fetch_online(lib, platform, names, path).await? {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_order_falls_back_and_cache_keys_are_namespaced() {
        let order = [ArtworkSource::Romm, ArtworkSource::Online];
        assert_ne!(key("romm:library-a:42", ArtworkSource::Romm), key("romm:library-a:42", ArtworkSource::Online));
        assert_ne!(key("romm:server-a:42", ArtworkSource::Romm), key("romm:server-b:42", ArtworkSource::Romm));
        assert_ne!(key("romm:library-a:42", ArtworkSource::Romm), custom_key("romm:library-a:42"));
        assert_eq!(select_cover(Some("player"), &order, |_| Some("automatic")), Some("player"));
        assert_eq!(select_cover(None, &order, |source| (source == ArtworkSource::Online).then_some("online")), Some("online"));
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
    fn a_game_folder_is_looked_up_by_its_name() {
        let entry = Entry { id: String::new(), path: "/missing/FF7".into(), file_name: "FF7".into(), is_folder: true, platform: "psx".into() };
        assert_eq!(candidate_names(&entry), ["FF7"]);
    }
}
