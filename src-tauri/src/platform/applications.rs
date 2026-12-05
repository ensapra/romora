//! How catalog applications are installed on the current platform.

use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use super::{HostOs, PlatformInfo};
use crate::catalog;
use crate::virustotal::VirusTotal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installation {
    Managed,
    ExternalApk,
    Unavailable,
}

impl Installation {
    fn for_platform(platform: &PlatformInfo) -> Self {
        if platform.capabilities.managed_app_installation {
            return Self::Managed;
        }
        match platform.os {
            HostOs::Android => Self::ExternalApk,
            _ => Self::Unavailable,
        }
    }

    pub fn current() -> Self {
        Self::for_platform(&super::current())
    }
}

pub async fn open_external_installer(
    app: &AppHandle,
    id: &str,
    accepted: Option<&str>,
) -> Result<(), String> {
    let manifest = catalog::bundled()
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| format!("{id} is not in the catalog"))?;
    let download = crate::github::resolve(&manifest, catalog::current_platform()).await?;
    let url = apk_url(&download.file, &download.url)?;
    app.state::<VirusTotal>()
        .check(&download)
        .await
        .allowed(accepted)?;
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|e| e.to_string())
}

fn apk_url(file: &str, url: &str) -> Result<reqwest::Url, String> {
    let url =
        reqwest::Url::parse(url).map_err(|_| "The catalog returned an invalid download URL")?;
    let is_apk = file
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("apk"));
    if !is_apk || url.scheme() != "https" || !url.username().is_empty() || url.password().is_some()
    {
        return Err("This catalog entry has no supported Android installer".into());
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_installation_policy() {
        for (os, arch, expected) in [
            ("windows", "x86_64", Installation::Managed),
            ("linux", "x86_64", Installation::Managed),
            ("macos", "aarch64", Installation::Managed),
            ("android", "aarch64", Installation::ExternalApk),
            ("ios", "aarch64", Installation::Unavailable),
        ] {
            assert_eq!(
                Installation::for_platform(&super::super::from_os_arch(os, arch)),
                expected
            );
        }
    }

    #[test]
    fn external_installer_requires_an_https_apk() {
        assert!(apk_url("Game.APK", "https://example.org/game.apk").is_ok());
        assert!(apk_url("Game.zip", "https://example.org/game.zip").is_err());
        assert!(apk_url("Game.apk", "file:///game.apk").is_err());
    }
}
