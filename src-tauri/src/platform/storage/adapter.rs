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

pub async fn copy_saf_document(app: &AppHandle<Wry>, uri: &SafUri, destination: &std::path::Path) -> Result<PathBuf, String> {
    crate::android_storage::copy_document(app, uri.as_str(), destination, None).await
}

pub async fn copy_saf_document_limited(
    app: &AppHandle<Wry>,
    uri: &SafUri,
    destination: &std::path::Path,
    max_bytes: u64,
) -> Result<PathBuf, String> {
    crate::android_storage::copy_document(app, uri.as_str(), destination, Some(max_bytes)).await
}

pub async fn copy_saf_tree_document(app: &AppHandle<Wry>, tree: &SafUri, document: &SafUri, destination: &std::path::Path) -> Result<PathBuf, String> {
    crate::android_storage::copy_directory(app, tree.as_str(), document.as_str(), destination).await
}

pub async fn list_saf_tree(app: &AppHandle<Wry>, uri: &SafUri) -> Result<Vec<SafEntry>, String> {
    crate::android_storage::list_tree(app, uri.as_str()).await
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
