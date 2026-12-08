//! The newest file of a GitHub repository's latest release (optionally counting pre-releases), for Romora's own Android updates
//! (`apk_update.rs`). Ports and emulators go through `addons::releases`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    body: Option<String>,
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
    /// The release notes.
    pub notes: Option<String>,
}

/// The first file whose name ends with `suffix` in `repo`'s newest GitHub release. With
/// `prerelease`, pre-releases count too: the newest published release that has such a file.
pub async fn latest_asset(repo: &str, suffix: &str, prerelease: bool) -> Result<Download, String> {
    let url = if prerelease {
        format!("https://api.github.com/repos/{repo}/releases?per_page=10")
    } else {
        format!("https://api.github.com/repos/{repo}/releases/latest")
    };
    let r = crate::http::client()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("{repo} has no published release ({})", r.status()));
    }
    let releases: Vec<Release> = if prerelease {
        r.json().await.map_err(|e| e.to_string())?
    } else {
        vec![r.json().await.map_err(|e| e.to_string())?]
    };
    pick(releases, suffix).ok_or_else(|| format!("No published release of {repo} has a file ending with `{suffix}`"))
}

/// The matching file of the first (newest) published release that has one.
fn pick(releases: Vec<Release>, suffix: &str) -> Option<Download> {
    releases.into_iter().filter(|r| !r.draft).find_map(|release| {
        let asset = release.assets.into_iter().find(|a| a.name.ends_with(suffix))?;
        Some(Download { version: release.tag_name, file: asset.name, url: asset.browser_download_url, size: asset.size, digest: asset.digest, notes: release.body })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_newest_published_release_with_the_file() {
        let releases: Vec<Release> = serde_json::from_str(
            r#"[
              {"tag_name":"v0.2.0-beta.1","draft":true,"assets":[{"name":"a.apk","browser_download_url":"u0","size":1}]},
              {"tag_name":"v0.1.37-beta.2","assets":[{"name":"notes.txt","browser_download_url":"u1","size":1}]},
              {"tag_name":"v0.1.37-beta.1","assets":[{"name":"a.apk","browser_download_url":"u2","size":1}]},
              {"tag_name":"v0.1.36","assets":[{"name":"a.apk","browser_download_url":"u3","size":1}]}
            ]"#,
        )
        .unwrap();
        let d = pick(releases, ".apk").unwrap();
        assert_eq!((d.version.as_str(), d.url.as_str()), ("v0.1.37-beta.1", "u2"));
    }
}
