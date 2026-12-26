//! Pictures from the web (Store icons, port covers, banners, screenshots, title screens,
//! console icons, badges), kept in Romora's cache folder. The webview loads them through the
//! `picture` scheme (`picture()` in the UI's api.ts), which serves the cached copy, or fetches
//! it once and keeps it, so pictures show offline and aren't downloaded again. They sit beside
//! the game covers, so Settings › Library › Artwork cache empties them too.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, Runtime};

use crate::library::Library;
use crate::sources::artwork;

pub const SCHEME: &str = "picture";

/// Pictures are small; anything bigger is not what was asked for.
const MAX_BYTES: usize = 8 * 1024 * 1024;

static FETCHES: OnceLock<tokio::sync::Semaphore> = OnceLock::new();

/// Adds the `picture` scheme to the app.
pub fn register<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder.register_asynchronous_uri_scheme_protocol(SCHEME, |ctx, request, responder| {
        let app = ctx.app_handle().clone();
        tauri::async_runtime::spawn(async move { responder.respond(serve(&app, &request).await) });
    })
}

async fn serve<R: Runtime>(app: &AppHandle<R>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let empty = |status| Response::builder().status(status).body(Vec::new()).expect("response");
    let Some(url) = address(request.uri().path()) else { return empty(StatusCode::BAD_REQUEST) };
    let Some(lib) = app.try_state::<Library>() else { return empty(StatusCode::SERVICE_UNAVAILABLE) };
    match picture(&lib.covers_dir(), &url).await {
        Some((bytes, mime)) => Response::builder()
            .header(header::CONTENT_TYPE, mime)
            .header(header::CACHE_CONTROL, "max-age=604800")
            .body(bytes)
            .expect("response"),
        None => empty(StatusCode::NOT_FOUND),
    }
}

/// The web address a `picture` URL carries: its path, percent-encoded. Only https.
fn address(path: &str) -> Option<String> {
    let raw = path.trim_start_matches('/');
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let url = String::from_utf8(out).ok()?;
    reqwest::Url::parse(&url).ok().filter(|u| u.scheme() == "https").map(|u| u.to_string())
}

fn cache_files(dir: &Path, url: &str) -> (PathBuf, PathBuf) {
    let key = sha1_smol::Sha1::from(url).digest().to_string();
    (dir.join(format!("web-{key}.img")), dir.join(format!("web-{key}.none")))
}

/// The picture at `url`, from the cache or fetched into it, with its type.
async fn picture(dir: &Path, url: &str) -> Option<(Vec<u8>, &'static str)> {
    let (file, miss) = cache_files(dir, url);
    if let Ok(bytes) = tokio::fs::read(&file).await
        && let Some(mime) = kind(&bytes)
    {
        return Some((bytes, mime));
    }
    if artwork::miss_is_fresh(&miss) {
        return None;
    }
    let _permit = FETCHES.get_or_init(|| tokio::sync::Semaphore::new(6)).acquire().await.ok()?;
    match fetch_any(url).await {
        // Gone or not a picture: not asked again for a while.
        Ok(None) => {
            tokio::fs::create_dir_all(dir).await.ok();
            tokio::fs::write(&miss, b"").await.ok();
            None
        }
        Ok(Some((bytes, mime))) => {
            keep(dir, &file, &bytes).await;
            Some((bytes, mime))
        }
        // Offline or the server failed: tried again next time.
        Err(e) => {
            log::debug!("Could not fetch {url}: {e}");
            None
        }
    }
}

/// The cached file of the picture at `url`, fetched first when needed. Only https.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub async fn file(dir: &Path, url: &str) -> Option<PathBuf> {
    let url = reqwest::Url::parse(url).ok().filter(|u| u.scheme() == "https")?.to_string();
    picture(dir, &url).await?;
    Some(cache_files(dir, &url).0)
}

/// Writes through a file of its own, so two views asking at once don't mix their writes.
async fn keep(dir: &Path, file: &Path, bytes: &[u8]) {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = file.with_extension(format!("{}.part", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    if tokio::fs::create_dir_all(dir).await.is_ok() && tokio::fs::write(&tmp, bytes).await.is_ok() && tokio::fs::rename(&tmp, file).await.is_err() {
        tokio::fs::remove_file(&tmp).await.ok();
    }
}

/// The picture at `url`, or for a covers Addon's lookup address, the first picture its search
/// finds. `Err` only when nothing answered, so offline misses aren't remembered.
async fn fetch_any(url: &str) -> Result<Option<(Vec<u8>, &'static str)>, String> {
    let urls = match crate::addons::pictures::found(url).await {
        None => return fetch(url).await,
        Some(found) => found?,
    };
    let mut error = None;
    let mut answered = urls.is_empty();
    for u in urls {
        match fetch(&u).await {
            Ok(Some(picture)) => return Ok(Some(picture)),
            Ok(None) => answered = true,
            Err(e) => error = Some(if url.contains("#romora-wallpaper=") { "Wallpaper image could not be fetched".into() } else { e }),
        }
    }
    match error {
        Some(e) if !answered => Err(e),
        _ => Ok(None),
    }
}

/// Downloads a picture: `None` when the server has none or sends something that isn't one.
async fn fetch(url: &str) -> Result<Option<(Vec<u8>, &'static str)>, String> {
    let url = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
    let mut res = crate::http::client().get(url).timeout(Duration::from_secs(30)).send().await.map_err(|e| e.to_string())?;
    if matches!(res.status(), StatusCode::NOT_FOUND | StatusCode::GONE) {
        return Ok(None);
    }
    res.error_for_status_ref().map_err(|e| e.to_string())?;
    if res.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(kind(&bytes).map(|mime| (bytes, mime)))
}

/// The picture's type from its first bytes, whatever the server called it: the formats
/// pictures on the web come in. Anything else is refused.
fn kind(b: &[u8]) -> Option<&'static str> {
    let text_start = || {
        let head = String::from_utf8_lossy(&b[..b.len().min(512)]).to_ascii_lowercase();
        let head = head.trim_start_matches('\u{feff}').trim_start();
        (head.starts_with("<svg") || (head.starts_with("<?xml") || head.starts_with("<!--")) && head.contains("<svg")).then_some("image/svg+xml")
    };
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if b.len() >= 12 && &b[4..8] == b"ftyp" && (&b[8..12] == b"avif" || &b[8..12] == b"avis") {
        Some("image/avif")
    } else if b.starts_with(&[0, 0, 1, 0]) {
        Some("image/x-icon")
    } else if b.is_empty() {
        None
    } else {
        text_start()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_address_back_and_only_takes_https() {
        assert_eq!(address("/https%3A%2F%2Fexample.com%2Fa%20b.png%3Fx%3D1").as_deref(), Some("https://example.com/a%20b.png?x=1"));
        assert_eq!(address("https%3A%2F%2Fexample.com%2Fi.png").as_deref(), Some("https://example.com/i.png"));
        assert_eq!(address("/http%3A%2F%2Fexample.com%2Fi.png"), None);
        assert_eq!(address("/file%3A%2F%2F%2Fetc%2Fpasswd"), None);
        assert_eq!(address("/https%3A%2F%2Fexample.com%2"), None, "a cut-off escape");
    }

    #[test]
    fn knows_pictures_by_their_bytes() {
        assert_eq!(kind(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(kind(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(kind(b"GIF89a.."), Some("image/gif"));
        assert_eq!(kind(b"<?xml version=\"1.0\"?>\n<svg xmlns=\"\"></svg>"), Some("image/svg+xml"));
        assert_eq!(kind(&[0, 0, 1, 0, 1, 0]), Some("image/x-icon"));
        assert_eq!(kind(b"<html><body>Not found</body></html>"), None);
        assert_eq!(kind(b""), None);
    }

    #[test]
    fn caches_by_address_beside_the_covers_so_clearing_empties_it() {
        let dir = std::env::temp_dir().join(format!("romora-web-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (file, miss) = cache_files(&dir, "https://example.com/i.png");
        assert_ne!(file, cache_files(&dir, "https://example.com/j.png").0);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, b"\x89PNG\r\n\x1a\n").unwrap();
        std::fs::write(&miss, b"").unwrap();
        artwork::clear_cache(&dir);
        assert!(!file.exists() && !miss.exists());
        std::fs::remove_dir_all(dir).ok();
    }
}
