use std::path::PathBuf;
use tauri::{AppHandle, Wry};

use super::types::{LocalFolder, SafUri};
use crate::android_storage::SafEntry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status { pub available: bool, pub message: Option<String> }

pub async fn tree_status(app: &AppHandle<Wry>, uri: &SafUri) -> Result<Status, String> {
    #[cfg(target_os = "android")]
    {
        let status = crate::android_storage::tree_status(app, uri.as_str()).await?;
        Ok(Status { available: status.available, message: status.message })
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, uri);
        Err("Android folders can only be opened on Android".into())
    }
}

pub fn local_status(folder: &LocalFolder) -> Status {
    let available = folder.path().is_dir();
    Status { available, message: (!available).then(|| format!("Folder not found: {}", folder.path().display())) }
}

pub async fn copy_saf_document(app: &AppHandle<Wry>, uri: &SafUri, destination: &std::path::Path, job: Option<&str>) -> Result<PathBuf, String> {
    crate::android_storage::copy_document_cancellable(app, uri.as_str(), destination, job).await
}

pub async fn copy_saf_document_limited(
    app: &AppHandle<Wry>,
    uri: &SafUri,
    destination: &std::path::Path,
    max_bytes: u64,
) -> Result<PathBuf, String> {
    crate::android_storage::copy_document_limited(app, uri.as_str(), destination, max_bytes).await
}

pub async fn read_selected_file(
    app: &AppHandle<Wry>, selection: &str, staging_dir: &std::path::Path, limit: u64,
) -> Result<Vec<u8>, String> {
    use tokio::io::AsyncReadExt;

    async fn read(path: &std::path::Path, limit: u64) -> Result<Vec<u8>, String> {
        let file = tokio::fs::File::open(path).await.map_err(|_| "That file is not available")?;
        let mut bytes = Vec::new();
        file.take(limit.saturating_add(1)).read_to_end(&mut bytes).await.map_err(|e| e.to_string())?;
        if bytes.len() as u64 > limit {
            return Err(format!("The selected file exceeds the {} MB limit", limit / (1024 * 1024)));
        }
        Ok(bytes)
    }

    if !selection.starts_with("content:") {
        return read(std::path::Path::new(selection), limit).await;
    }
    let uri = SafUri::parse(selection)?;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let staged = staging_dir.join(format!(".romora-pick-{}-{id}", std::process::id()));
    let result = async {
        crate::android_storage::copy_document_limited(app, uri.as_str(), &staged, limit).await?;
        read(&staged, limit).await
    }.await;
    let _ = tokio::fs::remove_file(staged).await;
    result
}

pub async fn copy_saf_tree_document(app: &AppHandle<Wry>, tree: &SafUri, document: &SafUri, destination: &std::path::Path, job: Option<&str>) -> Result<PathBuf, String> {
    crate::android_storage::copy_directory_cancellable(app, tree.as_str(), document.as_str(), destination, job).await
}

pub async fn list_saf_tree(app: &AppHandle<Wry>, uri: &SafUri) -> Result<Vec<SafEntry>, String> {
    crate::android_storage::list_tree(app, uri.as_str()).await
}

pub fn cancel_copy(app: &AppHandle<Wry>, job: &str) {
    crate::android_storage::cancel_copy(app, job)
}

pub async fn import_root(app: &AppHandle<Wry>, desktop_root: PathBuf) -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    { Ok(managed_import_root(app).await?.join("imported-games")) }
    #[cfg(not(target_os = "android"))]
    { let _ = app; Ok(desktop_root) }
}

pub async fn managed_import_root(app: &AppHandle<Wry>) -> Result<PathBuf, String> {
    crate::android_storage::managed_root(app).await
}

/// Human-readable description for the settings UI. The URI remains opaque to the filesystem.
pub fn display_tree(uri: &SafUri) -> String {
    let value = uri.as_str();
    fn decode(value: &str) -> String {
        let bytes = value.as_bytes(); let mut out = Vec::with_capacity(bytes.len()); let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                if let Some(byte) = std::str::from_utf8(&bytes[i+1..i+3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(byte); i += 3; continue; }
            }
            out.push(bytes[i]); i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    let Some(id) = value.split("/tree/").nth(1).and_then(|s| s.split('/').next()) else { return value.to_owned() };
    let id = decode(id);
    let (volume, path) = id.split_once(':').unwrap_or(("storage", &id));
    let volume = if volume.eq_ignore_ascii_case("primary") { "Internal storage".into() } else { format!("SD card {volume}") };
    let path = path.trim_matches('/').replace('/', " / ");
    if path.is_empty() { volume } else { format!("{volume} / {path}") }
}
