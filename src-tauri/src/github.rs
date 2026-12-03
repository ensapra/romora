//! Finds the file to download for a catalog entry, live from its GitHub releases.

use serde::{Deserialize, Serialize};

use crate::catalog::{Build, Manifest};

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// `sha256:<hex>`, published by GitHub for assets uploaded since mid 2025.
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

async fn latest(repo: &str, prerelease: bool) -> Result<Release, String> {
    let url = if prerelease {
        format!("https://api.github.com/repos/{repo}/releases?per_page=10")
    } else {
        format!("https://api.github.com/repos/{repo}/releases/latest")
    };
    let r = crate::romm::http()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if r.status() == reqwest::StatusCode::FORBIDDEN || r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("GitHub is rate limiting this device. Try again in a few minutes.".into());
    }
    if !r.status().is_success() {
        return Err(format!("{repo} has no published release ({})", r.status()));
    }
    if prerelease {
        let list: Vec<Release> = r.json().await.map_err(|e| e.to_string())?;
        list.into_iter().find(|x| !x.draft).ok_or_else(|| format!("{repo} has no releases"))
    } else {
        r.json().await.map_err(|e| e.to_string())
    }
}

fn pick(release: Release, build: &Build) -> Result<Download, String> {
    let re = regex_lite::Regex::new(&build.asset).map_err(|e| e.to_string())?;
    let mut hits = release.assets.into_iter().filter(|a| re.is_match(&a.name));
    let asset = hits
        .next()
        .ok_or_else(|| format!("No file in release {} matches `{}`", release.tag_name, build.asset))?;
    Ok(Download {
        version: release.tag_name,
        file: asset.name,
        url: asset.browser_download_url,
        size: asset.size,
        digest: asset.digest,
    })
}

/// The newest download of `manifest` for `platform`.
pub async fn resolve(manifest: &Manifest, platform: &str) -> Result<Download, String> {
    let build = manifest
        .build_for(platform)
        .ok_or_else(|| format!("{} has no build for this device", manifest.name))?;
    let repo = build.github.as_deref().unwrap_or(&manifest.source.github);
    pick(latest(repo, manifest.source.prerelease).await?, build)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_matching_asset() {
        let release: Release = serde_json::from_str(
            r#"{"tag_name":"v1","draft":false,"assets":[
                {"name":"app-dbg-windows.zip","browser_download_url":"https://x/1","size":1},
                {"name":"app-1.0-windows.zip","browser_download_url":"https://x/2","size":2}]}"#,
        )
        .unwrap();
        let build = Build {
            platform: "windows-x86_64".into(),
            asset: r"^app-[\d.]+-windows\.zip$".into(),
            github: None,
            executable: None,
            args: vec![],
        };
        let d = pick(release, &build).unwrap();
        assert_eq!(d.url, "https://x/2");
    }
}
