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
    let r = crate::romm::http()
        .get(url)
        .header("Accept", "application/vnd.github+json")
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
    // A per-platform repo (`build.github`) is always on GitHub.
    let (repo, forge) = match build.github.as_deref() {
        Some(repo) => (repo, None),
        None => (manifest.source.github.as_str(), manifest.source.forge.as_deref()),
    };
    let release = latest(repo, forge, manifest.source.prerelease).await?;
    match &build.url {
        Some(template) => from_url(release, template).await,
        None => pick(release, build),
    }
}

/// A build published outside the release (`url`): the release only gives the version.
async fn from_url(release: Release, template: &str) -> Result<Download, String> {
    let url = fill_url(template, &release.tag_name);
    let file = url.rsplit('/').next().filter(|f| !f.is_empty()).ok_or_else(|| format!("{url} names no file"))?.to_string();
    let r = crate::romm::http().head(&url).send().await.map_err(|e| format!("Could not reach {url}: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("{url} answered {}", r.status()));
    }
    let size = r.content_length().unwrap_or(0);
    Ok(Download { version: release.tag_name, file, url, size, digest: None })
}

/// `{version}` in a build's `url`: the release tag without a leading `v`.
fn fill_url(template: &str, tag: &str) -> String {
    template.replace("{version}", tag.strip_prefix('v').unwrap_or(tag))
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
    fn url_builds_use_the_release_version() {
        assert_eq!(
            fill_url("https://buildbot.libretro.com/stable/{version}/android/RetroArch_aarch64.apk", "v1.22.2"),
            "https://buildbot.libretro.com/stable/1.22.2/android/RetroArch_aarch64.apk"
        );
        assert_eq!(fill_url("https://x/{version}/a.apk", "2.0"), "https://x/2.0/a.apk");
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
