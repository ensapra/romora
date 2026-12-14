//! An entry's releases and the file to download from one. Releases come from the entry's
//! Addon when it lists them (its source verified them), else from the project's own forge
//! (GitHub, or a Forgejo/Gitea server). Each release is put in a channel, stable,
//! prerelease or nightly, and an install stays in its channel unless the player picks another.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::catalog::{Build, Manifest};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Prerelease,
    Nightly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub channel: Channel,
    /// Unix seconds.
    #[serde(default)]
    pub published: Option<i64>,
    #[serde(default)]
    pub assets: Vec<Asset>,
    /// The repository the forge says the release is in, when it moved since the catalog was made.
    #[serde(default)]
    pub repo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub size: u64,
    /// Lowercase hex.
    #[serde(default)]
    pub sha256: Option<String>,
    /// The platform id the source says the file is for, when it says.
    #[serde(default)]
    pub platform: Option<String>,
}

/// What installing would download.
#[derive(Debug, Clone, Serialize)]
pub struct Download {
    pub version: String,
    pub channel: Channel,
    pub file: String,
    pub url: String,
    pub size: u64,
    /// `sha256:<hex>` the download must match.
    pub digest: Option<String>,
}

// ---------------------------------------------------------------------------
// Forge releases

#[derive(Deserialize)]
struct ForgeRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<ForgeAsset>,
}

#[derive(Deserialize)]
struct ForgeAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// `sha256:<hex>`, published by GitHub for assets uploaded since mid 2025.
    #[serde(default)]
    digest: Option<String>,
}

/// The forge's releases address for `m`: the newest page, or with `latest`, its newest stable
/// release (GitHub and Forgejo both answer `releases/latest` with that one).
fn forge_url(m: &Manifest, latest: bool) -> String {
    let base = match &m.source.forge {
        Some(host) => format!("https://{host}/api/v1/repos/{}/releases", m.source.repo),
        None => format!("https://api.github.com/repos/{}/releases", m.source.repo),
    };
    match (latest, m.source.forge.is_some()) {
        (true, _) => format!("{base}/latest"),
        (false, true) => format!("{base}?limit=20"),
        (false, false) => format!("{base}?per_page=20"),
    }
}

/// Adds `latest`, the forge's newest stable release, when the newest page had no stable one
/// (a project publishing several nightlies a day pushes its stable release off that page).
fn with_latest_stable(mut list: Vec<Release>, latest: Option<ForgeRelease>) -> Vec<Release> {
    if list.iter().any(|r| r.channel == Channel::Stable) {
        return list;
    }
    for r in from_forge(latest.into_iter().collect()) {
        if r.channel == Channel::Stable && !list.iter().any(|x| x.version == r.version) {
            list.push(r);
        }
    }
    list
}

/// Which channel a forge release belongs to: nightly for rolling builds, prerelease for
/// anything marked so or versioned like one (`-beta`, `-rc`), else stable.
pub fn channel_of(tag: &str, name: &str, prerelease: bool) -> Channel {
    let text = format!("{tag} {name}").to_ascii_lowercase();
    let words = |w: &str| text.split(|c: char| !c.is_ascii_alphanumeric()).any(|x| x == w);
    if ["nightly", "continuous", "snapshot", "devbuild"].iter().any(|w| words(w)) || ["latest", "dev"].contains(&tag.to_ascii_lowercase().as_str()) {
        Channel::Nightly
    } else if prerelease || ["alpha", "beta", "rc", "pre", "preview"].iter().any(|w| words(w)) {
        Channel::Prerelease
    } else {
        Channel::Stable
    }
}

fn from_forge(list: Vec<ForgeRelease>) -> Vec<Release> {
    list.into_iter()
        .filter(|r| !r.draft)
        .map(|r| Release {
            channel: channel_of(&r.tag_name, r.name.as_deref().unwrap_or_default(), r.prerelease),
            published: r.published_at.as_deref().and_then(parse_time),
            assets: r
                .assets
                .into_iter()
                .map(|a| Asset {
                    sha256: a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).map(str::to_ascii_lowercase),
                    name: a.name,
                    url: a.browser_download_url,
                    size: a.size,
                    platform: None,
                })
                .collect(),
            version: r.tag_name,
            repo: None,
        })
        .collect()
}

fn parse_time(s: &str) -> Option<i64> {
    // `2025-08-27T00:58:35Z`: days from the civil date, no time zone library needed.
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.trim_end_matches('Z').split(':').map(|x| x.split('.').next().and_then(|v| v.parse::<i64>().ok()));
    let (h, min, sec) = (t.next()??, t.next()??, t.next().flatten().unwrap_or(0));
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146097 + doe - 719468) * 86400 + h * 3600 + min * 60 + sec)
}

async fn forge_releases(m: &Manifest) -> Result<Vec<Release>, String> {
    if m.source.gitlab {
        return Err(format!("{} is on GitLab, whose releases Romora doesn't read yet", m.name));
    }
    let server = m.source.forge.as_deref().unwrap_or("GitHub");
    let get = |url: String| crate::http::client().get(url).header("Accept", "application/vnd.github+json").send();
    let r = get(forge_url(m, false)).await.map_err(|e| format!("Could not reach {server}: {e}"))?;
    if r.status() == reqwest::StatusCode::FORBIDDEN || r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(format!("{server} is rate limiting this device. Try again in a few minutes."));
    }
    if !r.status().is_success() {
        return Err(format!("{} has no published releases ({})", m.source.repo, r.status()));
    }
    let list = from_forge(r.json().await.map_err(|e| e.to_string())?);
    if list.iter().any(|r| r.channel == Channel::Stable) {
        return Ok(list);
    }
    // Best effort: without a stable release the newest prerelease (or nothing) is used.
    let latest = match get(forge_url(m, true)).await {
        Ok(r) if r.status().is_success() => r.json::<ForgeRelease>().await.ok(),
        _ => None,
    };
    Ok(with_latest_stable(list, latest))
}

/// `m` with its repository set to the one that publishes `platform`'s builds.
pub fn for_platform(m: &Manifest, platform: &str) -> Manifest {
    let mut m = m.clone();
    m.source.repo = m.repo_for(platform).to_string();
    m
}

/// Every release of `m`, newest first: from its Addon when the Addon lists releases,
/// else from its forge.
pub async fn list(m: &Manifest) -> Result<Vec<Release>, String> {
    let mut list = match (super::addon_releases(m).await, &m.source.page) {
        (Some(r), _) => r?,
        (None, Some(page)) => super::page::releases(page).await?,
        // An app the player installs from its store has nothing for Romora to download.
        (None, None) if m.source.repo.is_empty() => Vec::new(),
        (None, None) => forge_releases(m).await?,
    };
    list.sort_by(|a, b| b.published.unwrap_or(0).cmp(&a.published.unwrap_or(0)));
    Ok(list)
}

/// The release to install: the asked-for version, else the newest in `channel`. Without a
/// channel, the newest stable one, or the newest prerelease of a project that publishes
/// nothing else; nightlies only when asked for.
pub fn choose<'a>(releases: &'a [Release], channel: Option<Channel>, version: Option<&str>) -> Option<&'a Release> {
    if let Some(v) = version {
        return releases.iter().find(|r| r.version == v);
    }
    match channel {
        Some(c) => releases.iter().find(|r| r.channel == c),
        None => releases
            .iter()
            .find(|r| r.channel == Channel::Stable)
            .or_else(|| releases.iter().find(|r| r.channel == Channel::Prerelease)),
    }
}

/// Whether an asset name is what `build` asks for.
pub fn matches(build: &Build, name: &str) -> bool {
    if let Some(glob) = &build.glob {
        return regex_lite::Regex::new(&super::script::glob_regex(glob)).is_ok_and(|re| re.is_match(name));
    }
    !build.asset.is_empty() && regex_lite::Regex::new(&build.asset).is_ok_and(|re| re.is_match(name))
}

/// The file of `release` for `platform`: the build's pattern decides, else the platform the
/// source names for each file. The digest comes from the source, the forge or the entry's pins.
pub fn pick(m: &Manifest, release: &Release, platform: &str) -> Result<Download, String> {
    let build = m.build_for(platform).ok_or_else(|| format!("{} has no build for this device", m.name))?;
    let platforms: Vec<&str> = crate::catalog::platform_ids(platform).collect();
    let asset = if build.glob.is_some() || !build.asset.is_empty() {
        release.assets.iter().find(|a| matches(build, &a.name))
    } else {
        release.assets.iter().find(|a| a.platform.as_deref().is_some_and(|p| platforms.contains(&p)))
    };
    let asset = asset.ok_or_else(|| format!("No file of release {} is for this device", release.version))?;
    let pinned = m.pins.get(&asset.name).map(|s| s.to_ascii_lowercase());
    if let (Some(a), Some(p)) = (&asset.sha256, &pinned) {
        if !a.eq_ignore_ascii_case(p) {
            return Err(format!("{} changed since its source checked it; not installing it", asset.name));
        }
    }
    Ok(Download {
        version: release.version.clone(),
        channel: release.channel,
        file: asset.name.clone(),
        url: asset.url.clone(),
        size: asset.size,
        digest: asset.sha256.clone().or(pinned).map(|h| format!("sha256:{h}")),
    })
}

/// A build published outside the release (`url`): the release only gives the version.
pub async fn from_url(release: &Release, template: &str) -> Result<Download, String> {
    let url = template.replace("{version}", release.version.strip_prefix('v').unwrap_or(&release.version));
    let file = url.rsplit('/').next().filter(|f| !f.is_empty()).ok_or_else(|| format!("{url} names no file"))?.to_string();
    let r = crate::http::client().head(&url).send().await.map_err(|e| format!("Could not reach {url}: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("{url} answered {}", r.status()));
    }
    let size = r.content_length().unwrap_or(0);
    Ok(Download { version: release.version.clone(), channel: release.channel, file, url, size, digest: None })
}

/// What to download for `m` on `platform`, in `channel` (or at `version`).
pub async fn resolve(m: &Manifest, platform: &str, channel: Option<Channel>, version: Option<&str>) -> Result<Download, String> {
    // An app the player installs from its store: the store page is where it comes from.
    if let Some(store) = m.store_page(platform).map(String::from) {
        return Ok(Download { version: String::new(), channel: Channel::Stable, file: String::new(), url: store, size: 0, digest: None });
    }
    let releases = list(&for_platform(m, platform)).await?;
    let release = choose(&releases, channel, version).ok_or_else(|| match (channel, version) {
        (_, Some(v)) => format!("{} has no release {v}", m.name),
        (Some(c), None) => format!("{} has no {} release", m.name, serde_json::to_value(c).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()),
        (None, None) => format!("{} has no stable release yet", m.name),
    })?;
    match m.build_for(platform).and_then(|b| b.url.as_deref()) {
        Some(template) => from_url(release, template).await,
        None => pick(m, release, platform),
    }
}

/// Releases an Addon script returned, checked one by one; bad ones are left out.
pub fn from_script(v: Value) -> Result<Vec<Release>, String> {
    let Value::Array(items) = v else { return Err("releases() must return an array".into()) };
    Ok(items
        .into_iter()
        .filter_map(|r| {
            let rel: Release = serde_json::from_value(r).map_err(|e| log::warn!("Skipping a release an Addon returned: {e}")).ok()?;
            let ok = rel.assets.iter().all(|a| a.url.starts_with("https://") && a.sha256.as_ref().is_none_or(|h| h.len() == 64));
            ok.then_some(rel)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::entry;
    use serde_json::json;

    fn port() -> Manifest {
        entry(json!({ "id": "z", "name": "Z", "kind": "port", "source": { "repo": "a/z" },
            "games": [{ "platform": "n64", "title": "Z" }],
            "builds": [{ "platform": "windows-x86_64", "glob": "Z-*-Windows.zip" }],
            "pins": { "Z-v2-Windows.zip": "ab".repeat(32) } }))
    }

    fn forge() -> Vec<Release> {
        from_forge(serde_json::from_value(json!([
            { "tag_name": "nightly", "published_at": "2026-12-05T10:00:00Z", "assets": [] },
            { "tag_name": "v3-beta.1", "published_at": "2026-12-01T00:00:00Z", "assets": [] },
            { "tag_name": "v2", "published_at": "2026-11-01T00:00:00Z",
              "assets": [{ "name": "Z-v2-Windows.zip", "browser_download_url": "https://x/z.zip", "size": 5 },
                         { "name": "Z-v2-Linux.zip", "browser_download_url": "https://x/l.zip", "size": 5, "digest": "sha256:CD" }] },
            { "tag_name": "v1", "draft": true, "assets": [] }
        ])).unwrap())
    }

    #[test]
    fn sorts_releases_into_channels() {
        let r = forge();
        assert_eq!(r.len(), 3, "drafts are left out");
        assert_eq!(r.iter().map(|x| x.channel).collect::<Vec<_>>(), [Channel::Nightly, Channel::Prerelease, Channel::Stable]);
        assert_eq!(channel_of("v1.0.0", "Xenia Canary", false), Channel::Stable);
        assert_eq!(channel_of("continuous", "", false), Channel::Nightly);
        assert_eq!(channel_of("v2.0", "", true), Channel::Prerelease);
        assert_eq!(parse_time("1970-01-02T00:00:01Z"), Some(86401));
    }

    #[test]
    fn stays_in_its_channel() {
        let r = forge();
        assert_eq!(choose(&r, None, None).unwrap().version, "v2");
        assert_eq!(choose(&r, Some(Channel::Prerelease), None).unwrap().version, "v3-beta.1");
        assert_eq!(choose(&r, Some(Channel::Nightly), None).unwrap().version, "nightly");
        assert_eq!(choose(&r, None, Some("v3-beta.1")).unwrap().version, "v3-beta.1");
        // A project that only publishes prereleases still installs by default; nightlies never.
        let only_beta: Vec<Release> = r.iter().filter(|x| x.channel != Channel::Stable).cloned().collect();
        assert_eq!(choose(&only_beta, None, None).unwrap().version, "v3-beta.1");
        let only_nightly: Vec<Release> = r.iter().filter(|x| x.channel == Channel::Nightly).cloned().collect();
        assert!(choose(&only_nightly, None, None).is_none());
    }

    #[test]
    fn finds_a_stable_release_past_the_nightlies() {
        // Longshot publishes several nightlies a day; its stable release falls off the first page.
        let nightlies: Vec<Release> = forge().into_iter().filter(|x| x.channel == Channel::Nightly).collect();
        let latest: ForgeRelease = serde_json::from_value(json!({ "tag_name": "v4.1.0", "published_at": "2026-12-08T05:23:57Z", "assets": [] })).unwrap();
        let list = with_latest_stable(nightlies.clone(), Some(latest));
        assert_eq!(choose(&list, None, None).unwrap().version, "v4.1.0");
        assert_eq!(choose(&list, Some(Channel::Nightly), None).unwrap().version, "nightly");
        // A list that already has a stable release is left as it is.
        let full = forge();
        let extra: ForgeRelease = serde_json::from_value(json!({ "tag_name": "v9", "assets": [] })).unwrap();
        assert_eq!(with_latest_stable(full.clone(), Some(extra)).len(), full.len());
        assert_eq!(with_latest_stable(nightlies.clone(), None).len(), nightlies.len());
    }

    #[test]
    fn picks_the_file_and_its_checksum() {
        let m = port();
        let r = forge();
        let d = pick(&m, &r[2], "windows-x86_64").unwrap();
        assert_eq!((d.file.as_str(), d.digest.as_deref()), ("Z-v2-Windows.zip", Some(&*format!("sha256:{}", "ab".repeat(32)))));
        assert!(pick(&m, &r[2], "linux-x86_64").is_err());
        // A file the forge now reports differently from what the source pinned is refused.
        let mut changed = r[2].clone();
        changed.assets[0].sha256 = Some("ef".repeat(32));
        assert!(pick(&m, &changed, "windows-x86_64").unwrap_err().contains("changed"));
    }

    #[test]
    fn platform_tagged_assets_need_no_pattern() {
        let m = entry(json!({ "id": "e", "name": "E", "kind": "emulator", "systems": ["gba"], "source": { "repo": "a/e" },
            "builds": [{ "platform": "linux-x86_64" }] }));
        let rel = Release { version: "1".into(), channel: Channel::Stable, published: None, repo: None, assets: vec![
            Asset { name: "e-arm.AppImage".into(), url: "https://x/1".into(), size: 1, sha256: None, platform: Some("linux-aarch64".into()) },
            Asset { name: "e-x64.AppImage".into(), url: "https://x/2".into(), size: 1, sha256: Some("aa".repeat(32)), platform: Some("linux-x86_64".into()) },
        ] };
        let d = pick(&m, &rel, "linux-x86_64").unwrap();
        assert_eq!(d.url, "https://x/2");
        assert!(d.digest.unwrap().starts_with("sha256:aa"));
    }
}
