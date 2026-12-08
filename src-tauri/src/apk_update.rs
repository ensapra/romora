//! Android self-update. Romora downloads the APK of its newest GitHub release itself, checks it
//! against the SHA-256 that GitHub publishes and that it is signed with the same key as the
//! installed app, then opens Android's install screen. Android always asks the player to
//! confirm an install from outside a store; nothing else is left for them to do.
//!
//! The APK waits in the app's cache (`updates/`), which the FileProvider shares, so a closed
//! install screen can be reopened without downloading again. Older files are removed.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::downloads::{download_verified, Digest};

const REPO: &str = "ensapra/romora";
const ASSET_SUFFIX: &str = "_android_arm64.apk";
const RELEASE_DOWNLOADS: &str = "https://github.com/ensapra/romora/releases/download/";
const PROGRESS_EVENT: &str = "apk-update-progress";

#[derive(Clone, Serialize)]
struct Progress {
    received: u64,
    total: Option<u64>,
}

#[derive(Serialize)]
pub struct ApkUpdate {
    version: String,
    notes: String,
}

/// The newest release with an APK (betas too with `prerelease`) when it is newer than this app.
/// Asked from Rust: the webview's content security policy only lets it talk to the app itself.
#[tauri::command]
pub async fn check_apk_update(app: AppHandle, prerelease: Option<bool>) -> Result<Option<ApkUpdate>, String> {
    let release = crate::github::latest_asset(REPO, ASSET_SUFFIX, prerelease.unwrap_or(false)).await?;
    let version = release.version.trim_start_matches('v').to_owned();
    let current = app.package_info().version.to_string();
    Ok((parse_version(&version).is_some() && is_newer(&version, &current))
        .then(|| ApkUpdate { version, notes: release.notes.unwrap_or_default() }))
}

/// Downloads the newest release's APK when it is newer than this app, and returns its version.
/// With `prerelease`, beta pre-releases count too.
#[tauri::command]
pub async fn download_apk_update(app: AppHandle, prerelease: Option<bool>) -> Result<String, String> {
    let release = crate::github::latest_asset(REPO, ASSET_SUFFIX, prerelease.unwrap_or(false)).await?;
    let version = release.version.trim_start_matches('v').to_owned();
    let current = app.package_info().version.to_string();
    if parse_version(&version).is_none() || !is_newer(&version, &current) {
        return Err(format!("Romora {current} is already the newest version."));
    }
    if !release.url.starts_with(RELEASE_DOWNLOADS) {
        return Err("The release points somewhere other than Romora's GitHub releases.".into());
    }
    let digest = release
        .digest
        .as_deref()
        .and_then(Digest::parse)
        .ok_or("This release has no published checksum, so Romora won't install it.")?;

    let dir = updates_dir(&app)?;
    let target = dir.join(apk_name(&version));
    remove_others(&dir, &apk_name(&version));
    if !target.is_file() {
        let mut last_percent = None;
        let emitter = app.clone();
        download_verified(&release.url, &target, &digest, move |received, total| {
            // A few hundred events for the whole file, not one per network chunk.
            let percent = total.filter(|t| *t > 0).map(|t| received * 100 / t);
            if percent.is_none() || percent != last_percent {
                last_percent = percent;
                emitter.emit(PROGRESS_EVENT, Progress { received, total }).ok();
            }
        })
        .await?;
    }
    if let Err(e) = native::check_signer(&app, &target) {
        std::fs::remove_file(&target).ok();
        return Err(e);
    }
    Ok(version)
}

/// Opens Android's install screen for an update that `download_apk_update` fetched. Asks for
/// "Install unknown apps" permission first when Romora doesn't have it yet.
#[tauri::command]
pub async fn install_apk_update(app: AppHandle, version: String) -> Result<(), String> {
    if parse_version(&version).is_none() {
        return Err("Not a Romora version".into());
    }
    let target = updates_dir(&app)?.join(apk_name(&version));
    if !target.is_file() {
        return Err(format!("Romora {version} is not downloaded yet."));
    }
    native::install(&app, &target)
}

/// Removes downloaded updates that are already installed. Runs at start on Android.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn clean_installed(app: &AppHandle) {
    let current = app.package_info().version.to_string();
    let Ok(dir) = updates_dir(app) else { return };
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let pending = version_of(&name).is_some_and(|v| is_newer(v, &current));
        if !pending {
            std::fs::remove_file(entry.path()).ok();
        }
    }
}

fn updates_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Keeps only `keep` (and its partial download) in `dir`.
fn remove_others(dir: &Path, keep: &str) {
    let part = format!("{keep}.part");
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if name != keep && name.to_string_lossy() != part {
            std::fs::remove_file(entry.path()).ok();
        }
    }
}

fn apk_name(version: &str) -> String {
    format!("Romora_{version}.apk")
}

fn version_of(file: &str) -> Option<&str> {
    let rest = file.strip_prefix("Romora_")?;
    let version = rest.strip_suffix(".apk.part").or_else(|| rest.strip_suffix(".apk"))?;
    parse_version(version).map(|_| version)
}

/// `1.2.3` or a pre-release such as `1.2.3-beta.1`. Semver only allows letters, digits, dots and
/// hyphens, which also keeps file names safe; build metadata (`+...`) is refused.
fn parse_version(v: &str) -> Option<semver::Version> {
    semver::Version::parse(v).ok().filter(|v| v.build.is_empty())
}

/// Semver order: a stable release is newer than its betas (0.1.37 > 0.1.37-beta.2 > 0.1.37-beta.1).
fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), semver::Version::parse(current).ok()) {
        (Some(a), Some(b)) => a > b,
        (Some(_), None) => true,
        _ => false,
    }
}

#[cfg(target_os = "android")]
mod native {
    use std::path::Path;

    use serde::{Deserialize, Serialize};
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    struct AppUpdatePlugin(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::<Wry>::new("apk-update")
            .setup(|app, api| {
                let handle = api.register_android_plugin("dev.romora.app", "AppUpdatePlugin")?;
                app.manage(AppUpdatePlugin(handle));
                Ok(())
            })
            .build()
    }

    #[derive(Serialize)]
    struct ApkRequest {
        path: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ApkCheck {
        same_package: bool,
        /// None when Android can't read the signature of the file.
        same_signer: Option<bool>,
    }

    fn plugin_handle(app: &AppHandle) -> Result<&PluginHandle<Wry>, String> {
        app.try_state::<AppUpdatePlugin>()
            .map(|state| &state.inner().0)
            .ok_or_else(|| "Android update bridge is not available".into())
    }

    fn request(path: &Path) -> ApkRequest {
        ApkRequest { path: path.to_string_lossy().into_owned() }
    }

    pub fn check_signer(app: &AppHandle, apk: &Path) -> Result<(), String> {
        let check: ApkCheck = plugin_handle(app)?
            .run_mobile_plugin("checkApk", request(apk))
            .map_err(|e| e.to_string())?;
        if !check.same_package {
            return Err("The downloaded file is not a Romora update.".into());
        }
        if check.same_signer == Some(false) {
            return Err("This update is signed with a different key than the Romora you have, so Android \
                        would refuse it. Uninstall Romora and install the new version once from GitHub; \
                        later updates then install from here."
                .into());
        }
        Ok(())
    }

    pub fn install(app: &AppHandle, apk: &Path) -> Result<(), String> {
        plugin_handle(app)?
            .run_mobile_plugin::<serde_json::Value>("installApk", request(apk))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "android")]
pub use native::plugin;

#[cfg(not(target_os = "android"))]
mod native {
    use std::path::Path;

    use tauri::AppHandle;

    pub fn check_signer(_app: &AppHandle, _apk: &Path) -> Result<(), String> {
        Err("APK updates are only for Android.".into())
    }

    pub fn install(_app: &AppHandle, _apk: &Path) -> Result<(), String> {
        Err("APK updates are only for Android.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_release_numbers() {
        assert!(is_newer("0.1.32", "0.1.31"));
        assert!(is_newer("0.2.0", "0.1.99"));
        assert!(is_newer("1.0.0", "0.9.9-dev"));
        assert!(!is_newer("0.1.31", "0.1.31"));
        assert!(!is_newer("0.1.30", "0.1.31"));
        assert!(!is_newer("0.1", "0.0.1"));
        assert!(!is_newer("../0.1.32", "0.1.31"));
        assert!(is_newer("0.1.37", "0.1.37-beta.1"));
        assert!(is_newer("0.1.37-beta.10", "0.1.37-beta.9"));
        assert!(is_newer("0.1.37-beta.1", "0.1.36"));
        assert!(!is_newer("0.1.37-beta.1", "0.1.37"));
    }

    #[test]
    fn only_plain_versions_become_file_names() {
        assert_eq!(parse_version("0.1.32"), Some(semver::Version::new(0, 1, 32)));
        assert!(parse_version("0.1.37-beta.1").is_some());
        assert_eq!(parse_version("0.1.37-beta/../x"), None);
        assert_eq!(parse_version("0.1.37+build"), None);
        assert_eq!(parse_version("0.1.32/../x"), None);
        assert_eq!(parse_version("0..1"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("+1.2.3"), None);
        assert_eq!(version_of("Romora_0.1.32.apk"), Some("0.1.32"));
        assert_eq!(version_of("Romora_0.1.32.apk.part"), Some("0.1.32"));
        assert_eq!(version_of("Romora_0.1.37-beta.1.apk"), Some("0.1.37-beta.1"));
        assert_eq!(version_of("other.apk"), None);
    }

    #[test]
    fn keeps_only_the_wanted_update() {
        let dir = std::env::temp_dir().join(format!("romora-apk-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["Romora_0.1.30.apk", "Romora_0.1.31.apk.part", "Romora_0.1.31.apk"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        remove_others(&dir, "Romora_0.1.31.apk");
        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["Romora_0.1.31.apk", "Romora_0.1.31.apk.part"]);
        std::fs::remove_dir_all(dir).ok();
    }
}
