//! VirusTotal results for the files Romora installs, read without downloading anything.
//!
//! A scheduled Action (`.github/workflows/virustotal.yml`) looks up every catalog build's
//! current release file on VirusTotal by its SHA-256 and publishes `virustotal.json` on the
//! `virustotal` branch. The API key lives only in that workflow's repo secret; the app needs
//! none. The Store shows the result before install, a file flagged by enough engines is not
//! installed, and the SHA-256 also checks the download when GitHub publishes no digest.
//! See `docs/virustotal.md`.

use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::downloads::Digest;
use crate::addons::releases::Download;
use crate::published::Published;

const URL: &str = "https://raw.githubusercontent.com/ensapra/romora/virustotal/virustotal.json";
const FRESH_FOR: Duration = Duration::from_secs(60 * 60);
/// Engines that must call a file malicious before Romora refuses to install it. One or two
/// detections on an emulator are usually false positives, so those only show a caution.
pub const BLOCK_AT: u32 = 3;

// ---------------------------------------------------------------------------
// virustotal.json

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReportFile {
    /// Results by lowercase SHA-256.
    #[serde(default)]
    pub files: HashMap<String, Report>,
    /// SHA-256 and size of each release file, by download link, hashed by the workflow for
    /// files GitHub publishes no digest for.
    #[serde(default)]
    pub assets: HashMap<String, AssetHash>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Report {
    /// Uploaded to VirusTotal, analysis not finished yet.
    #[serde(default)]
    pub pending: bool,
    #[serde(default)]
    pub malicious: u32,
    /// Engines that gave a verdict.
    #[serde(default)]
    pub engines: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetHash {
    pub sha256: String,
    pub size: u64,
}

// ---------------------------------------------------------------------------
// What the Store shows

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// No engine flags it.
    Clean,
    /// A few engines flag it, below `BLOCK_AT`.
    Caution,
    /// Enough engines flag it that Romora won't install it.
    Flagged,
    /// Sent to VirusTotal, waiting for the result.
    Pending,
    /// Not checked yet (a new release, or the check is not set up).
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct Scan {
    pub status: Status,
    /// Engines calling it malicious.
    pub flagged: u32,
    pub engines: u32,
    /// The file's page on virustotal.com.
    pub link: Option<String>,
}

/// The result for one release file, and its SHA-256 if known from any source.
#[derive(Debug, Clone)]
pub struct Check {
    pub scan: Scan,
    pub sha256: Option<String>,
}

impl Check {
    /// Blocks installs of files flagged by `BLOCK_AT` engines or more, unless the player chose
    /// "Install anyway" for this exact file (`accepted` is its SHA-256). Accepting one release
    /// never lets a later, different file through.
    pub fn allowed(&self, accepted: Option<&str>) -> Result<(), String> {
        let ok = accepted.is_some_and(|a| self.sha256.as_deref() == Some(a));
        match self.scan.status {
            Status::Flagged if !ok => Err(format!(
                "VirusTotal: {} of {} security engines flag this file as malicious, so Romora didn't install it. \
                 Use Install anyway in the Store if you trust it.",
                self.scan.flagged, self.scan.engines
            )),
            _ => Ok(()),
        }
    }
}

/// `sha256:<hex>` from GitHub, or the workflow's hash when the size still matches (a file
/// replaced under the same name gets a new size, and then the old hash is not used).
fn sha256_of(d: &Download, file: &ReportFile) -> Option<String> {
    let published = match d.digest.as_deref().and_then(Digest::parse) {
        Some(Digest::Sha256(hex)) => Some(hex),
        _ => None,
    };
    published.or_else(|| {
        let a = file.assets.get(&d.url).filter(|a| a.size == d.size)?;
        match Digest::parse(&format!("sha256:{}", a.sha256))? {
            Digest::Sha256(hex) => Some(hex),
            Digest::Sha1(_) => None,
        }
    })
}

pub fn check(d: &Download, file: &ReportFile) -> Check {
    let sha256 = sha256_of(d, file);
    let report = sha256.as_ref().and_then(|h| file.files.get(h));
    let link = sha256.as_ref().map(|h| format!("https://www.virustotal.com/gui/file/{h}"));
    let scan = match report {
        None => Scan { status: Status::Unknown, flagged: 0, engines: 0, link: None },
        Some(r) if r.pending => Scan { status: Status::Pending, flagged: 0, engines: 0, link },
        Some(r) => Scan {
            status: match r.malicious {
                0 => Status::Clean,
                n if n < BLOCK_AT => Status::Caution,
                _ => Status::Flagged,
            },
            flagged: r.malicious,
            engines: r.engines,
            link,
        },
    };
    Check { scan, sha256 }
}

pub struct VirusTotal {
    file: Published<ReportFile>,
}

impl VirusTotal {
    pub fn new(app: &AppHandle) -> Self {
        let cache = app.path().app_cache_dir().expect("cache dir").join("virustotal.json");
        Self { file: Published::new(URL, cache, FRESH_FOR) }
    }

    pub async fn check(&self, d: &Download) -> Check {
        check(d, &self.file.get().await.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn download(digest: Option<&str>) -> Download {
        Download {
            version: "v1".into(),
            channel: crate::addons::releases::Channel::Stable,
            file: "app.zip".into(),
            url: "https://github.com/o/r/releases/download/v1/app.zip".into(),
            size: 5,
            digest: digest.map(Into::into),
        }
    }

    fn reports(json: &str) -> ReportFile {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn grades_by_engine_count() {
        let file = reports(&format!(
            r#"{{"files":{{"{H}":{{"malicious":0,"engines":70}}}}}}"#
        ));
        let c = check(&download(Some(&format!("sha256:{}", H.to_uppercase()))), &file);
        assert_eq!(c.scan.status, Status::Clean);
        assert_eq!(c.sha256.as_deref(), Some(H));
        assert!(c.scan.link.unwrap().ends_with(H));

        for (n, status) in [(1, Status::Caution), (BLOCK_AT - 1, Status::Caution), (BLOCK_AT, Status::Flagged)] {
            let file = reports(&format!(r#"{{"files":{{"{H}":{{"malicious":{n},"engines":70}}}}}}"#));
            let c = check(&download(Some(&format!("sha256:{H}"))), &file);
            assert_eq!(c.scan.status, status);
            assert_eq!(c.allowed(None).is_err(), status == Status::Flagged);
            assert!(c.allowed(Some(H)).is_ok());
            assert_eq!(c.allowed(Some(&"0".repeat(64))).is_err(), status == Status::Flagged);
        }
    }

    #[test]
    fn pending_and_unknown_still_install() {
        let file = reports(&format!(r#"{{"files":{{"{H}":{{"pending":true}}}}}}"#));
        let c = check(&download(Some(&format!("sha256:{H}"))), &file);
        assert_eq!(c.scan.status, Status::Pending);
        assert!(c.allowed(None).is_ok());
        let c = check(&download(None), &ReportFile::default());
        assert_eq!(c.scan.status, Status::Unknown);
        assert!(c.sha256.is_none() && c.allowed(None).is_ok());
    }

    #[test]
    fn uses_the_workflow_hash_only_while_the_size_matches() {
        let d = download(None);
        let file = reports(&format!(
            r#"{{"files":{{"{H}":{{"malicious":0,"engines":60}}}},"assets":{{"{}":{{"sha256":"{H}","size":5}}}}}}"#,
            d.url
        ));
        assert_eq!(check(&d, &file).sha256.as_deref(), Some(H));
        assert_eq!(check(&d, &file).scan.status, Status::Clean);
        let replaced = Download { size: 6, ..d };
        assert_eq!(check(&replaced, &file).sha256, None);
    }

    #[test]
    fn github_digest_wins_over_the_workflow_hash() {
        let other = "0".repeat(64);
        let d = download(Some(&format!("sha256:{other}")));
        let file = reports(&format!(r#"{{"assets":{{"{}":{{"sha256":"{H}","size":5}}}}}}"#, d.url));
        assert_eq!(check(&d, &file).sha256, Some(other));
    }
}
