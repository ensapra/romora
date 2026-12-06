//! The newest file of a GitHub repository's latest release, for Romora's own Android updates
//! (`apk_update.rs`). Ports and emulators go through `addons::releases`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Download {
    pub version: String,
    pub file: String,
    pub url: String,
    pub size: u64,
    pub digest: Option<String>,
}

/// The first file of `repo`'s newest GitHub release whose name ends with `suffix`.
pub async fn latest_asset(repo: &str, suffix: &str) -> Result<Download, String> {
    let r = crate::http::client()
        .get(format!("https://api.github.com/repos/{repo}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("{repo} has no published release ({})", r.status()));
    }
    let release: Release = r.json().await.map_err(|e| e.to_string())?;
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name.ends_with(suffix))
        .ok_or_else(|| format!("No file in release {} ends with `{suffix}`", release.tag_name))?;
    Ok(Download { version: release.tag_name, file: asset.name, url: asset.browser_download_url, size: asset.size, digest: asset.digest })
}
