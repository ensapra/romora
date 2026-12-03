//! Installing recomps and emulators from the catalog into `<app data>/apps/<id>/`.

use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

use crate::{catalog, github};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub version: String,
    pub file: String,
    /// Where it was unpacked (or the downloaded file itself, when it is not a zip).
    pub path: String,
}

fn apps_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("apps"))
}

fn read_installed(dir: &Path) -> Option<Installed> {
    serde_json::from_str(&std::fs::read_to_string(dir.join("romora.json")).ok()?).ok()
}

#[tauri::command]
pub fn installed_apps(app: AppHandle) -> Result<Vec<Installed>, String> {
    let dir = apps_dir(&app)?;
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(Vec::new()) };
    Ok(entries.flatten().filter_map(|e| read_installed(&e.path())).collect())
}

#[derive(Clone, Serialize)]
struct Progress {
    id: String,
    received: u64,
    total: u64,
}

#[derive(Clone, Serialize)]
struct Finished {
    id: String,
    error: Option<String>,
    cancelled: bool,
}

/// Downloads the latest release of a catalog entry in the background. Reports through the
/// same `download-progress` / `download-finished` events as games, with id `app:<id>`.
#[tauri::command]
pub async fn install_app(app: AppHandle, id: String) -> Result<(), String> {
    let manifest = catalog::bundled()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("{id} is not in the catalog"))?;
    let download = github::resolve(&manifest, catalog::current_platform()).await?;
    let dir = apps_dir(&app)?.join(&manifest.id);
    tauri::async_runtime::spawn(async move {
        let event_id = format!("app:{}", manifest.id);
        let result = fetch_and_unpack(&app, &event_id, &download, &dir).await;
        let _ = app.emit("download-finished", Finished { id: event_id, error: result.err(), cancelled: false });
    });
    Ok(())
}

async fn fetch_and_unpack(app: &AppHandle, event_id: &str, d: &github::Download, dir: &Path) -> Result<(), String> {
    let staging = dir.with_extension("download");
    let _ = tokio::fs::remove_dir_all(&staging).await;
    tokio::fs::create_dir_all(&staging).await.map_err(|e| e.to_string())?;
    let file_path = staging.join(&d.file);

    let response = crate::romm::http().get(&d.url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("GitHub answered {} for {}", response.status(), d.file));
    }
    let total = response.content_length().unwrap_or(d.size);
    let mut file = tokio::fs::File::create(&file_path).await.map_err(|e| e.to_string())?;
    let mut stream = response.bytes_stream();
    let mut received = 0u64;
    let mut last = std::time::Instant::now();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download interrupted: {e}"))?;
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
        if last.elapsed().as_millis() >= 200 {
            last = std::time::Instant::now();
            let _ = app.emit("download-progress", Progress { id: event_id.into(), received, total });
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    // Unpack zips; other formats (7z, tar, AppImage, apk) stay as downloaded for now.
    let path = if d.file.to_lowercase().ends_with(".zip") {
        let zip_path = file_path.clone();
        let out = staging.join("app");
        let out2 = out.clone();
        tauri::async_runtime::spawn_blocking(move || unzip(&zip_path, &out2))
            .await
            .map_err(|e| e.to_string())??;
        let _ = std::fs::remove_file(&file_path);
        out
    } else {
        if d.file.to_lowercase().ends_with(".appimage") {
            make_executable(&file_path);
        }
        file_path
    };

    let relative = path.strip_prefix(&staging).unwrap_or(&path).to_path_buf();
    let _ = tokio::fs::remove_dir_all(dir).await;
    tokio::fs::rename(&staging, dir).await.map_err(|e| e.to_string())?;
    let info = Installed {
        id: dir.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        version: d.version.clone(),
        file: d.file.clone(),
        path: dir.join(relative).to_string_lossy().into_owned(),
    };
    let json = serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?;
    tokio::fs::write(dir.join("romora.json"), json).await.map_err(|e| e.to_string())?;
    let _ = app.emit("download-progress", Progress { id: event_id.into(), received, total: received });
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) {}

fn unzip(zip_path: &Path, out: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Could not open the zip: {e}"))?;
    // `extract` refuses entries that would land outside `out`.
    archive.extract(out).map_err(|e| format!("Could not unpack: {e}"))
}

#[tauri::command]
pub async fn uninstall_app(app: AppHandle, id: String) -> Result<(), String> {
    if id.is_empty() || id.contains(['/', '\\', '.']) {
        return Err("invalid id".into());
    }
    let dir = apps_dir(&app)?.join(&id);
    if dir.is_dir() {
        tokio::fs::remove_dir_all(&dir).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}
