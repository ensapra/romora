//! Catalog updates without reinstalling: on launch (and every few hours while open) the app
//! downloads the catalog that CI publishes from main after every entry was checked, so new
//! ports and emulators show up straight away. See `docs/catalog-updates.md`.
//!
//! The file is signed with the app's updater key and only used when the signature checks
//! out, its schema is one this app reads, and it is not older than the one in use. It is
//! kept on disk (and checked again when read back), so the app starts with the last good
//! catalog offline; without one it uses the catalog built into the app.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use super::Manifest;

const URL: &str = "https://raw.githubusercontent.com/ensapra/romora/catalog-data/catalog.signed.json";
/// Bundle layout this app reads (`SCHEMA` in `scripts/catalog-bundle.mjs`).
const SCHEMA: u32 = 1;
/// How often an open app looks again.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Far above the real size (about 150 KB), so a broken server can't fill memory.
const MAX_BYTES: usize = 16 * 1024 * 1024;
const CACHE: &str = "catalog.signed.json";
const META: &str = "catalog.meta.json";
/// Tells the UI to load the Store again.
const CHANGED_EVENT: &str = "catalog-changed";

/// What Settings > Store shows.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    /// The catalog in use was downloaded, not the one built into the app.
    pub downloaded: bool,
    /// When the catalog in use last changed on main, in Unix seconds; unknown for the built-in one.
    pub generated: Option<i64>,
    pub entries: usize,
    /// Last time the app looked for a newer catalog, in Unix seconds.
    pub checked_at: Option<i64>,
    /// Why the last look failed.
    pub error: Option<String>,
    /// Look on launch and every few hours.
    pub auto: bool,
}

/// What a download said, kept beside the cached file.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Meta {
    etag: Option<String>,
    checked_at: Option<i64>,
}

/// The published file: the bundle exactly as signed, and its signature.
#[derive(Deserialize)]
struct Envelope {
    signature: String,
    catalog: String,
}

#[derive(Deserialize)]
struct Bundle {
    schema: u32,
    generated: i64,
    /// Each catalog file's TOML, read with the same checks as the built-in ones.
    entries: Vec<String>,
}

/// A checked catalog, ready to use.
#[derive(Debug)]
struct Verified {
    generated: i64,
    manifests: Vec<Manifest>,
}

pub struct LiveCatalog {
    dir: PathBuf,
    status: Mutex<Status>,
    /// One look at a time.
    busy: tokio::sync::Mutex<()>,
}

impl LiveCatalog {
    /// Puts the last downloaded catalog in place, if there is a good one on disk.
    pub fn new(app: &AppHandle) -> Self {
        let dir = app.path().app_cache_dir().expect("cache dir");
        let meta = read_meta(&dir);
        let mut status = Status { entries: super::bundled().len(), checked_at: meta.checked_at, ..Status::default() };
        if let Ok(text) = std::fs::read_to_string(dir.join(CACHE)) {
            match open(&text, &public_key(), &app_version()) {
                Ok(v) => install(&mut status, v),
                Err(e) => log::warn!("Ignoring the saved catalog: {e}"),
            }
        }
        Self { dir, status: Mutex::new(status), busy: tokio::sync::Mutex::new(()) }
    }

    /// Looks now, then every few hours while automatic updates are on.
    pub fn start(app: &AppHandle) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                if auto(&app) {
                    app.state::<LiveCatalog>().refresh(&app).await;
                }
                tokio::time::sleep(EVERY).await;
            }
        });
    }

    pub fn status(&self, auto: bool) -> Status {
        Status { auto, ..self.status.lock().unwrap().clone() }
    }

    /// Downloads the published catalog if it changed, and uses it once it checks out.
    /// Failures leave the catalog in use as it is and show in the status.
    async fn refresh(&self, app: &AppHandle) {
        let _one = self.busy.lock().await;
        let mut meta = read_meta(&self.dir);
        let in_use = self.status.lock().unwrap().generated;
        let result = match download(meta.etag.as_deref()).await {
            Ok(None) => Ok(None),
            Ok(Some((text, etag))) => open(&text, &public_key(), &app_version())
                .and_then(|v| match in_use {
                    Some(g) if v.generated < g => Err("the published catalog is older than the one in use".into()),
                    _ => Ok(v),
                })
                .map(|v| Some((v, text, etag))),
            Err(e) => Err(e),
        };
        meta.checked_at = Some(now());
        let mut status = self.status.lock().unwrap();
        status.checked_at = meta.checked_at;
        status.error = None;
        let mut changed = false;
        match result {
            Ok(None) => {}
            Ok(Some((v, text, etag))) => {
                changed = Some(v.generated) != status.generated;
                std::fs::create_dir_all(&self.dir).ok();
                if std::fs::write(self.dir.join(CACHE), text).is_ok() {
                    meta.etag = etag;
                }
                install(&mut status, v);
            }
            Err(e) => {
                log::warn!("Catalog update failed: {e}");
                status.error = Some(e);
            }
        }
        drop(status);
        if let Ok(text) = serde_json::to_string(&meta) {
            std::fs::write(self.dir.join(META), text).ok();
        }
        if changed {
            log::info!("Catalog updated");
            app.emit(CHANGED_EVENT, ()).ok();
        }
    }
}

fn install(status: &mut Status, v: Verified) {
    status.downloaded = true;
    status.generated = Some(v.generated);
    status.entries = v.manifests.len();
    super::replace(v.manifests);
}

/// Checks a published file and reads its entries. Entries this app can't read, or that ask
/// for a newer app (`min_app`), are left out.
fn open(text: &str, public_key: &str, app: &semver::Version) -> Result<Verified, String> {
    let envelope: Envelope = serde_json::from_str(text).map_err(|e| format!("not a catalog file: {e}"))?;
    verify(envelope.catalog.as_bytes(), &envelope.signature, public_key)?;
    let bundle: Bundle = serde_json::from_str(&envelope.catalog).map_err(|e| format!("unreadable catalog: {e}"))?;
    if bundle.schema != SCHEMA {
        return Err(format!("the published catalog needs a newer Romora (format {})", bundle.schema));
    }
    let manifests: Vec<Manifest> = bundle
        .entries
        .iter()
        .filter_map(|t| Manifest::parse(t).map_err(|e| log::warn!("Skipping a catalog entry this version can't read: {e}")).ok())
        .filter(|m| m.readable_by(app))
        .collect();
    if manifests.is_empty() {
        return Err("the published catalog has no entries this version can read".into());
    }
    Ok(Verified { generated: bundle.generated, manifests })
}

/// A minisign signature as `tauri signer sign` writes it (base64 of the `.sig` text),
/// checked against the updater's public key (base64 of the `.pub` text).
fn verify(data: &[u8], signature: &str, public_key: &str) -> Result<(), String> {
    use base64::Engine;
    let text = |b64: &str| -> Result<String, String> {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| e.to_string())?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    };
    let key = minisign_verify::PublicKey::decode(&text(public_key)?).map_err(|e| format!("bad public key: {e}"))?;
    let sig = minisign_verify::Signature::decode(&text(signature)?).map_err(|e| format!("bad signature: {e}"))?;
    key.verify(data, &sig, false).map_err(|_| "the catalog's signature doesn't match".to_string())
}

/// The updater's public key from tauri.conf.json, which signs app updates too.
fn public_key() -> String {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json");
        conf["plugins"]["updater"]["pubkey"].as_str().expect("updater pubkey").to_string()
    })
    .clone()
}

fn app_version() -> semver::Version {
    semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("package version")
}

/// The published file, or `None` when it hasn't changed since `etag`.
async fn download(etag: Option<&str>) -> Result<Option<(String, Option<String>)>, String> {
    let mut request = crate::http::client().get(URL).timeout(Duration::from_secs(20));
    if let Some(etag) = etag {
        request = request.header(reqwest::header::IF_NONE_MATCH, etag);
    }
    let r = request.send().await.map_err(|e| format!("couldn't reach GitHub: {e}"))?;
    if r.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(None);
    }
    if !r.status().is_success() {
        return Err(format!("GitHub answered {}", r.status()));
    }
    if r.content_length().is_some_and(|n| n as usize > MAX_BYTES) {
        return Err("the published catalog is too large".into());
    }
    let etag = r.headers().get(reqwest::header::ETAG).and_then(|v| v.to_str().ok()).map(str::to_string);
    let bytes = r.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("the published catalog is too large".into());
    }
    let text = String::from_utf8(bytes.to_vec()).map_err(|_| "the published catalog is not text".to_string())?;
    Ok(Some((text, etag)))
}

fn read_meta(dir: &std::path::Path) -> Meta {
    std::fs::read_to_string(dir.join(META)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn auto(app: &AppHandle) -> bool {
    !app.state::<crate::library::Library>().settings().catalog_updates_off
}

// ---------------------------------------------------------------------------
// Commands

#[tauri::command]
pub fn catalog_status(app: AppHandle, live: State<'_, LiveCatalog>) -> Status {
    live.status(auto(&app))
}

/// Settings > Store: look for a newer catalog now.
#[tauri::command]
pub async fn update_catalog(app: AppHandle) -> Result<Status, String> {
    let live = app.state::<LiveCatalog>();
    live.refresh(&app).await;
    Ok(live.status(auto(&app)))
}

#[tauri::command]
pub fn set_catalog_auto(app: AppHandle, on: bool) -> Result<(), String> {
    let lib = app.state::<crate::library::Library>();
    lib.update_config(|c| c.settings.catalog_updates_off = !on)?;
    if on {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { app.state::<LiveCatalog>().refresh(&app).await });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Signed with a throwaway key made for these tests (`tauri signer generate`); its
    // public key is TEST_KEY. Bundle: one good entry, one asking for Romora 99, one broken.
    const SIGNED: &str = include_str!("testdata/catalog.signed.json");
    const TEST_KEY: &str = include_str!("testdata/test-key.pub");

    fn v(s: &str) -> semver::Version {
        semver::Version::parse(s).unwrap()
    }

    #[test]
    fn reads_a_signed_catalog_and_skips_what_this_app_cant_use() {
        let got = open(SIGNED, TEST_KEY, &v("0.1.0")).unwrap();
        let ids: Vec<_> = got.manifests.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["testemu"]);
        assert_eq!(got.generated, 1_796_500_000);
        let newer = open(SIGNED, TEST_KEY, &v("99.0.0")).unwrap();
        assert_eq!(newer.manifests.len(), 2);
    }

    #[test]
    fn refuses_a_changed_catalog() {
        let tampered = SIGNED.replace("Test Emulator", "Evil Emulator");
        assert_ne!(tampered, SIGNED);
        assert!(open(&tampered, TEST_KEY, &v("0.1.0")).unwrap_err().contains("signature"));
    }

    #[test]
    fn refuses_another_key() {
        assert!(open(SIGNED, &public_key(), &v("0.1.0")).is_err());
    }

    #[test]
    fn app_key_is_readable() {
        verify(b"x", "", &public_key()).unwrap_err();
        assert!(!public_key().is_empty());
    }
}
