//! Desktop self-update check, optionally counting beta pre-releases.
//!
//! The check finds the newest release itself (stable only, or with "Include betas" pre-releases
//! too) and reads that release's own `latest.json`; the configured endpoint
//! (`releases/latest/download/latest.json`) 404s while only betas exist. Either way the Tauri updater checks
//! the signature inside it, and the update is handed to the updater plugin's own JavaScript
//! `Update` (download, install) through the webview's resource table, like its own `check`.

use serde::Serialize;
use tauri::{Runtime, Webview};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMetadata {
    rid: tauri::ResourceId,
    current_version: String,
    version: String,
    date: Option<String>,
    body: Option<String>,
    raw_json: serde_json::Value,
}

/// Like the updater plugin's `check`; with `prerelease`, betas are offered too.
#[tauri::command]
pub async fn check_app_update<R: Runtime>(webview: Webview<R>, prerelease: Option<bool>) -> Result<Option<UpdateMetadata>, String> {
    imp::check(webview, prerelease.unwrap_or(false)).await
}

#[cfg(desktop)]
mod imp {
    use tauri::{Manager, Runtime, Webview};
    use tauri_plugin_updater::UpdaterExt;

    use super::UpdateMetadata;

    const REPO: &str = "ensapra/romora";
    const RELEASE_DOWNLOADS: &str = "https://github.com/ensapra/romora/releases/download/";

    pub async fn check<R: Runtime>(webview: Webview<R>, prerelease: bool) -> Result<Option<UpdateMetadata>, String> {
        // Always resolve the release ourselves: the configured endpoint (releases/latest) 404s while
        // only betas exist, and a clear message beats the updater's "could not fetch release JSON".
        let asset = crate::github::latest_asset(REPO, "latest.json", prerelease).await.map_err(|e| {
            if prerelease || e.starts_with("Could not reach") { e } else { format!("No stable release yet. Turn on Include betas to get beta updates. ({e})") }
        })?;
        if !asset.url.starts_with(RELEASE_DOWNLOADS) {
            return Err("The release points somewhere other than Romora's GitHub releases.".into());
        }
        let url = asset.url.parse().map_err(|e| format!("{e}"))?;
        let builder = webview.updater_builder().endpoints(vec![url]).map_err(|e| e.to_string())?;
        let update = builder.build().map_err(|e| e.to_string())?.check().await.map_err(|e| {
            let e = e.to_string();
            // The updater's own wording names its internal platform keys; say what it means.
            if e.contains("`platforms` object") {
                format!("Romora {} has no update for this system yet. Try again later.", asset.version)
            } else {
                e
            }
        })?;
        Ok(update.map(|update| UpdateMetadata {
            current_version: update.current_version.clone(),
            version: update.version.clone(),
            date: update.raw_json.get("pub_date").and_then(|d| d.as_str()).map(str::to_owned),
            body: update.body.clone(),
            raw_json: update.raw_json.clone(),
            rid: webview.resources_table().add(update),
        }))
    }
}

#[cfg(mobile)]
mod imp {
    use tauri::{Runtime, Webview};

    use super::UpdateMetadata;

    pub async fn check<R: Runtime>(_webview: Webview<R>, _prerelease: bool) -> Result<Option<UpdateMetadata>, String> {
        Err("Desktop updates are not available here.".into())
    }
}
