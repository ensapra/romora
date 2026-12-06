//! Finds the file to download for a catalog entry, live from its GitHub releases (or those
//! of a Forgejo or Gitea server, whose releases API has the same shape).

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

/// The releases API of `repo`: GitHub's, or that of the Forgejo or Gitea server `forge`.
fn releases_url(repo: &str, forge: Option<&str>, prerelease: bool) -> String {
    match (forge, prerelease) {
        (Some(host), true) => format!("https://{host}/api/v1/repos/{repo}/releases?limit=10"),
        (Some(host), false) => format!("https://{host}/api/v1/repos/{repo}/releases/latest"),
        (None, true) => format!("https://api.github.com/repos/{repo}/releases?per_page=10"),
        (None, false) => format!("https://api.github.com/repos/{repo}/releases/latest"),
    }
}

async fn latest(repo: &str, forge: Option<&str>, prerelease: bool) -> Result<Release, String> {
    let url = releases_url(repo, forge, prerelease);
    let server = forge.unwrap_or("GitHub");
    let request = crate::romm::http().get(url).header("Accept", "application/vnd.github+json");
    let r = with_test_token(request, forge)
        .send()
        .await
        .map_err(|e| format!("Could not reach {server}: {e}"))?;
    if r.status() == reqwest::StatusCode::FORBIDDEN || r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(format!("{server} is rate limiting this device. Try again in a few minutes."));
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

/// Tests that ask GitHub for many releases (the catalog verification in CI) sign in with the
/// workflow's `GITHUB_TOKEN`, past the 60 requests an hour GitHub allows anonymous callers.
/// The app itself never sends a token, and none goes to a forge.
#[cfg(test)]
fn with_test_token(request: reqwest::RequestBuilder, forge: Option<&str>) -> reqwest::RequestBuilder {
    match std::env::var("GITHUB_TOKEN").ok().filter(|t| !t.is_empty() && forge.is_none()) {
        Some(token) => request.bearer_auth(token),
        None => request,
    }
}

#[cfg(not(test))]
fn with_test_token(request: reqwest::RequestBuilder, _forge: Option<&str>) -> reqwest::RequestBuilder {
    request
}

fn pick(release: Release, build: &Build) -> Result<Download, String> {
    let re = regex_lite::Regex::new(&build.asset).map_err(|e| e.to_string())?;
    pick_by(release, |name| re.is_match(name), &build.asset)
}

fn pick_by(release: Release, wanted: impl Fn(&str) -> bool, what: &str) -> Result<Download, String> {
    let asset = release
        .assets
        .into_iter()
        .find(|a| wanted(&a.name))
        .ok_or_else(|| format!("No file in release {} matches `{what}`", release.tag_name))?;
    Ok(Download {
        version: release.tag_name,
        file: asset.name,
        url: asset.browser_download_url,
        size: asset.size,
        digest: asset.digest,
    })
}

/// The first file of `repo`'s newest GitHub release whose name ends with `suffix`.
pub async fn latest_asset(repo: &str, suffix: &str) -> Result<Download, String> {
    pick_by(latest(repo, None, false).await?, |name| name.ends_with(suffix), suffix)
}

/// The newest download of `manifest` for `platform`.
pub async fn resolve(manifest: &Manifest, platform: &str) -> Result<Download, String> {
    let build = manifest
        .build_for(platform)
        .ok_or_else(|| format!("{} has no build for this device", manifest.name))?;
    resolve_build(manifest, build).await
}

/// The newest download of one of `manifest`'s builds.
pub async fn resolve_build(manifest: &Manifest, build: &Build) -> Result<Download, String> {
    // A per-platform repo (`build.github`) is always on GitHub.
    let (repo, forge) = match build.github.as_deref() {
        Some(repo) => (repo, None),
        None => (manifest.source.github.as_str(), manifest.source.forge.as_deref()),
    };
    pick(latest(repo, forge, manifest.source.prerelease).await?, build)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forge_repos_use_the_servers_own_api() {
        assert_eq!(releases_url("o/r", None, false), "https://api.github.com/repos/o/r/releases/latest");
        assert_eq!(
            releases_url("eden-emu/eden", Some("git.eden-emu.dev"), false),
            "https://git.eden-emu.dev/api/v1/repos/eden-emu/eden/releases/latest"
        );
        assert_eq!(releases_url("o/r", Some("x.org"), true), "https://x.org/api/v1/repos/o/r/releases?limit=10");
    }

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
            ..Default::default()
        };
        let d = pick(release, &build).unwrap();
        assert_eq!(d.url, "https://x/2");
    }
}
