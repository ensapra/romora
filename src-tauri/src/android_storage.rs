//! Android Storage Access Framework bridge.
//!
//! SAF URIs are opaque document identifiers, never `PathBuf`s. Listing reads provider
//! metadata; callers stage only the selected game directory or imported files into the
//! app's private storage before passing a normal filesystem path to the launcher.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Wry, plugin::{Builder, PluginApi, PluginHandle}, Manager};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SafTreeSelection {
    pub kind: String,
    pub uri: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SafFileSelection {
    pub kind: String,
    pub uri: String,
    pub name: String,
    pub mime_type: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SafEntry {
    pub uri: String,
    pub document_id: String,
    pub name: String,
    pub relative_path: String,
    pub is_dir: bool,
    pub mime_type: Option<String>,
    pub size: Option<u64>,
    pub modified_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TreeStatus {
    pub available: bool,
    pub message: Option<String>,
}

#[cfg(target_os = "android")]
struct AndroidStoragePlugin(PluginHandle<Wry>);

#[cfg(target_os = "android")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TreeRequest<'a> { tree_uri: &'a str }

#[cfg(target_os = "android")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CopyDocumentRequest<'a> { uri: &'a str, destination: String, job_id: Option<&'a str>, max_bytes: Option<u64> }

#[cfg(target_os = "android")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CopyDirectoryRequest<'a> { tree_uri: &'a str, document_uri: &'a str, destination: String, job_id: Option<&'a str> }

#[cfg(target_os = "android")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CancelCopyRequest<'a> { job_id: &'a str }

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct EntriesResponse { entries: Vec<SafEntry> }

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct PathResponse { path: PathBuf }

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct FilesResponse { files: Vec<SafFileSelection> }

#[cfg(target_os = "android")]
pub fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
    Builder::<Wry>::new("android-storage")
        .setup(|app, api| {
            let handle = api.register_android_plugin("dev.romora.app", "AndroidStoragePlugin")?;
            app.manage(AndroidStoragePlugin(handle));
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
fn handle(app: &AppHandle<Wry>) -> Result<tauri::State<'_, AndroidStoragePlugin>, String> {
    app.try_state::<AndroidStoragePlugin>().ok_or_else(|| "Android storage bridge is not available".into())
}

/// Open the native ACTION_OPEN_DOCUMENT_TREE picker. The returned URI has a persisted
/// read grant and can be reopened until the user revokes it or removes the storage volume.
#[tauri::command]
pub async fn android_pick_tree(app: AppHandle<Wry>) -> Result<Option<SafTreeSelection>, String> {
    #[cfg(target_os = "android")]
    { return handle(&app)?.0.run_mobile_plugin("pickTree", ()).map_err(|e| e.to_string()); }
    #[cfg(not(target_os = "android"))]
    { let _ = app; Err("The Storage Access Framework is available on Android only.".into()) }
}

/// Open the system multi-file picker and persist read access for each selected document.
#[tauri::command]
pub async fn android_pick_files(app: AppHandle<Wry>) -> Result<Vec<SafFileSelection>, String> {
    #[cfg(target_os = "android")]
    {
        let response: FilesResponse = handle(&app)?.0.run_mobile_plugin("pickFiles", ()).map_err(|e| e.to_string())?;
        return Ok(response.files);
    }
    #[cfg(not(target_os = "android"))]
    { let _ = app; Err("The Storage Access Framework is available on Android only.".into()) }
}

#[tauri::command]
pub async fn android_pick_image(app: AppHandle<Wry>) -> Result<Option<SafFileSelection>, String> {
    #[cfg(target_os = "android")]
    { return handle(&app)?.0.run_mobile_plugin("pickImage", ()).map_err(|e| e.to_string()); }
    #[cfg(not(target_os = "android"))]
    { let _ = app; Err("The Storage Access Framework is available on Android only.".into()) }
}

/// Private app-owned staging root. External SAF trees are never copied wholesale here.
pub async fn managed_root(app: &AppHandle<Wry>) -> Result<PathBuf, String> {
    managed_root_now(app)
}

/// `managed_root`, for callers that aren't async.
pub fn managed_root_now(app: &AppHandle<Wry>) -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    {
        let response: PathResponse = handle(app)?.0.run_mobile_plugin("managedRoot", ()).map_err(|e| e.to_string())?;
        return Ok(response.path);
    }
    #[cfg(not(target_os = "android"))]
    { let _ = app; Err("Android managed storage is available on Android only.".into()) }
}

/// List document metadata under a persisted tree grant. No file contents are read here.
pub async fn list_tree(app: &AppHandle<Wry>, tree_uri: &str) -> Result<Vec<SafEntry>, String> {
    #[cfg(target_os = "android")]
    {
        let response: EntriesResponse = handle(app)?.0
            .run_mobile_plugin("listTree", TreeRequest { tree_uri })
            .map_err(|e| e.to_string())?;
        return Ok(response.entries);
    }
    #[cfg(not(target_os = "android"))]
    { let _ = (app, tree_uri); Err("SAF folder listing is available on Android only.".into()) }
}

/// Stage one selected game directory into app-private storage, preserving relative file names
/// required by cue sheets, playlists, and multi-disc games.
pub async fn copy_directory(
    app: &AppHandle<Wry>, tree_uri: &str, document_uri: &str, destination: &Path,
) -> Result<PathBuf, String> {
    copy_directory_cancellable(app, tree_uri, document_uri, destination, None).await
}

pub async fn copy_directory_cancellable(
    app: &AppHandle<Wry>, tree_uri: &str, document_uri: &str, destination: &Path, job_id: Option<&str>,
) -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    {
        let response: PathResponse = handle(app)?.0
            .run_mobile_plugin("copyDirectory", CopyDirectoryRequest {
                tree_uri, document_uri, destination: destination.to_string_lossy().into_owned(), job_id,
            })
            .map_err(|e| e.to_string())?;
        return Ok(response.path);
    }
    #[cfg(not(target_os = "android"))]
    { let _ = (app, tree_uri, document_uri, destination); Err("SAF staging is available on Android only.".into()) }
}

/// Stage one imported ROM or companion file into app-private storage.
pub async fn copy_document(app: &AppHandle<Wry>, uri: &str, destination: &Path) -> Result<PathBuf, String> {
    copy_document_cancellable_limited(app, uri, destination, None, None).await
}

pub async fn copy_document_cancellable(app: &AppHandle<Wry>, uri: &str, destination: &Path, job_id: Option<&str>) -> Result<PathBuf, String> {
    copy_document_cancellable_limited(app, uri, destination, job_id, None).await
}

pub async fn copy_document_limited(app: &AppHandle<Wry>, uri: &str, destination: &Path, max_bytes: u64) -> Result<PathBuf, String> {
    copy_document_cancellable_limited(app, uri, destination, None, Some(max_bytes)).await
}

pub async fn copy_document_cancellable_limited(app: &AppHandle<Wry>, uri: &str, destination: &Path, job_id: Option<&str>, max_bytes: Option<u64>) -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    {
        let response: PathResponse = handle(app)?.0
            .run_mobile_plugin("copyDocument", CopyDocumentRequest { uri, destination: destination.to_string_lossy().into_owned(), job_id, max_bytes })
            .map_err(|e| e.to_string())?;
        return Ok(response.path);
    }
    #[cfg(not(target_os = "android"))]
    { let _ = (app, uri, destination); Err("SAF staging is available on Android only.".into()) }
}

pub fn cancel_copy(app: &AppHandle<Wry>, job_id: &str) {
    #[cfg(target_os = "android")]
    if let Ok(plugin) = handle(app) {
        let _ = plugin.0.run_mobile_plugin::<serde_json::Value>("cancelCopy", CancelCopyRequest { job_id });
    }
    #[cfg(not(target_os = "android"))]
    let _ = (app, job_id);
}

/// Check persisted permission and volume availability. This deliberately returns a status
/// object so settings can show a clear re-pick action without losing the saved URI.
pub async fn tree_status(app: &AppHandle<Wry>, tree_uri: &str) -> Result<TreeStatus, String> {
    #[cfg(target_os = "android")]
    { return handle(app)?.0.run_mobile_plugin("treeStatus", TreeRequest { tree_uri }).map_err(|e| e.to_string()); }
    #[cfg(not(target_os = "android"))]
    { let _ = (app, tree_uri); Err("SAF status is available on Android only.".into()) }
}

#[cfg(target_os = "android")]
#[derive(Serialize)]
struct ProviderRequest<'a> { authority: &'a str }

#[cfg(target_os = "android")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MirrorRequest<'a> { tree_uri: &'a str, subpath: &'a str, local: String, direction: &'a str, remove: Vec<String> }

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct UriResponse { uri: Option<String> }

#[cfg(target_os = "android")]
#[derive(Deserialize)]
struct FilesCount { files: usize }

/// The folder grant Romora holds for another app's shared folder (`authority` is its
/// DocumentsProvider), if the player allowed it.
pub fn provider_access(app: &AppHandle<Wry>, authority: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        let r: UriResponse = handle(app)?.0.run_mobile_plugin("providerAccess", ProviderRequest { authority }).map_err(|e| e.to_string())?;
        return Ok(r.uri);
    }
    #[cfg(not(target_os = "android"))]
    { let _ = (app, authority); Ok(None) }
}

/// Opens the system folder picker at another app's shared folder; the grant, if allowed.
pub fn pick_provider(app: &AppHandle<Wry>, authority: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        let r: UriResponse = handle(app)?.0.run_mobile_plugin("pickProvider", ProviderRequest { authority }).map_err(|e| e.to_string())?;
        return Ok(r.uri);
    }
    #[cfg(not(target_os = "android"))]
    { let _ = (app, authority); Ok(None) }
}

/// Which way `mirror_provider` copies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mirror {
    /// From the app's folder to Romora's private copy.
    Pull,
    /// From Romora's private copy to the app's folder. `remove`: paths in it to delete there
    /// first, files before the folders they leave empty.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    Push { remove: Vec<String> },
}

/// Keeps `local` (inside Romora's private storage) in step with `subpath` of a granted app
/// folder: newer or missing files are copied the given way. Nothing is deleted in the app but
/// the exact files `Mirror::Push` names. Returns how many files it copied.
pub fn mirror_provider(app: &AppHandle<Wry>, tree_uri: &str, subpath: &str, local: &Path, way: Mirror) -> Result<usize, String> {
    #[cfg(target_os = "android")]
    {
        let (direction, remove) = match way {
            Mirror::Push { remove } => ("push", remove),
            Mirror::Pull => ("pull", Vec::new()),
        };
        let r: FilesCount = handle(app)?.0
            .run_mobile_plugin("mirrorProvider", MirrorRequest { tree_uri, subpath, local: local.to_string_lossy().into_owned(), direction, remove })
            .map_err(|e| e.to_string())?;
        return Ok(r.files);
    }
    #[cfg(not(target_os = "android"))]
    { let _ = (app, tree_uri, subpath, local, way); Err("App folders are available on Android only.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saf_ids_are_explicit_tagged_values_not_filesystem_paths() {
        let tree = SafTreeSelection { kind: "saf-tree".into(), uri: "content://provider/tree/primary%3ARoms".into(), label: "ROMs".into() };
        let json = serde_json::to_value(&tree).unwrap();
        assert_eq!(json["kind"], "saf-tree");
        assert_eq!(json["uri"], tree.uri);
        assert!(!Path::new(&tree.uri).is_absolute());
        let entry = SafEntry { uri: "content://provider/tree/rom/document/rom".into(), document_id: "primary:Roms/game.rom".into(),
            name: "game.rom".into(), relative_path: "snes/game.rom".into(), is_dir: false, mime_type: Some("application/octet-stream".into()),
            size: Some(128), modified_ms: None };
        let serialized = serde_json::to_value(entry).unwrap();
        assert_eq!(serialized["isDir"], false);
        assert_eq!(serialized["relativePath"], "snes/game.rom");
    }
}
