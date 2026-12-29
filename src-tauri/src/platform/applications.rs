//! How catalog applications are installed on the current platform.
//!
//! Computers unpack ports and emulators into Romora's own folders. On Android each emulator is
//! an app of its own: the download queue fetches and checks its APK like any other download,
//! then Android's install screen installs it (the player confirms there). Whether it is
//! installed comes from Android itself, so an emulator installed from a store counts too.

use std::path::Path;

use tauri::AppHandle;

use super::PlatformInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installation {
    Managed,
    Unavailable,
}

impl Installation {
    fn for_platform(platform: &PlatformInfo) -> Self {
        if platform.capabilities.managed_app_installation { Self::Managed } else { Self::Unavailable }
    }

    pub fn current() -> Self {
        Self::for_platform(&super::current())
    }
}

/// An Android app that is installed, with its version name and its own icon (a PNG data URL).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct AndroidApp {
    pub package: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// When Android first installed this copy (unix milliseconds). Updates keep it; uninstalling
    /// deletes everything the app held, so a later time means it started over.
    #[serde(default)]
    pub installed_at: Option<i64>,
    /// When Android last installed or updated it (unix milliseconds).
    #[serde(default)]
    pub updated_at: Option<i64>,
}

/// When Android first installed the copy of `package` it has now. None off Android, or when it
/// isn't installed.
pub fn installed_at(app: &AppHandle, package: &str) -> Option<i64> {
    find_installed(app, package)?.installed_at
}

fn find_installed(app: &AppHandle, package: &str) -> Option<AndroidApp> {
    if package.is_empty() {
        return None;
    }
    installed_packages(app, &[package.to_string()]).into_iter().next()
}

/// Whether a downloaded file is an Android app to hand to Android's installer.
pub fn is_apk(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("apk"))
}

/// The launcher icon inside a downloaded APK, as a PNG data URL. None off Android.
pub fn apk_icon(app: &AppHandle, apk: &Path) -> Option<String> {
    native::apk_icon(app, apk).map_err(|e| log::warn!("Could not read the icon of {}: {e}", apk.display())).ok().flatten()
}

/// Which of `packages` Android has installed. Always empty off Android.
pub fn installed_packages(app: &AppHandle, packages: &[String]) -> Vec<AndroidApp> {
    native::installed_packages(app, packages).unwrap_or_else(|e| {
        log::warn!("Could not ask Android which apps are installed: {e}");
        Vec::new()
    })
}

/// What a downloaded APK says about itself: its app id and who signed it.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct ApkFile {
    #[serde(default)]
    pub package: Option<String>,
    /// SHA-256 of each signing certificate (lowercase hex), earlier rotated keys included.
    #[serde(default)]
    pub signers: Vec<String>,
}

/// The app id and signers of a downloaded APK. Empty off Android or when Android can't read it.
pub fn apk_file(app: &AppHandle, apk: &Path) -> ApkFile {
    let mut f = native::apk_file(app, apk).map_err(|e| log::warn!("Could not read {}: {e}", apk.display())).unwrap_or_default();
    f.package = f.package.filter(|p| !p.is_empty());
    f
}

/// The document tree an app with Romora's save bridge gives its saves through (see
/// `patched`). None for any other app.
pub(crate) fn patched_tree(app: &AppHandle, package: &str) -> Result<Option<String>, String> {
    native::patch_tree(app, package)
}

/// Whether an APK signed by `signers` comes from the developer whose certificate is
/// `expected`. Unknown when Android couldn't read the signature.
pub fn signed_by(signers: &[String], expected: &str) -> Option<bool> {
    (!signers.is_empty()).then(|| signers.iter().any(|s| s.eq_ignore_ascii_case(expected)))
}

/// Whether Android would take `apk` over the copy of the app installed now, going by who signed
/// them. None when it isn't installed, or when Android can't tell: its install screen decides then.
pub(crate) fn replaces_installed(app: &AppHandle, apk: &Path) -> Option<bool> {
    native::apk_replaces(app, apk).unwrap_or_else(|e| {
        log::warn!("Could not compare the signature of {}: {e}", apk.display());
        None
    })
}

/// Opens Android's install screen for `name`'s APK, which the download queue fetched, and
/// blocks until the player has closed it, so call it off the async runtime. True when Android
/// now has the APK's version of the app; false when the player declined.
///
/// The app gets Romora's save bridge first (see `patched`), also when the switch is off but the
/// installed copy has it. A failed patch is an error, never a plain install.
pub fn open_installer(app: &AppHandle, apk: &Path, name: &str) -> Result<bool, String> {
    let package = apk_file(app, apk).package.unwrap_or_default();
    let updated_at = || find_installed(app, &package).and_then(|a| a.updated_at);
    let before = updated_at();
    let says = if !super::patched::is_active() && super::patched::tree(app, &package)?.is_none() {
        native::open_installer(app, apk)?
    } else {
        super::patched::check_replaceable(app, &package, name)?;
        let patched = native::patch_apk(app, apk)?;
        let result = native::open_installer(app, &patched);
        let _ = std::fs::remove_file(patched);
        result?
    };
    Ok(really_installed(says, before, updated_at()))
}

/// Whether the install screen installed something. `says`: Android has the APK's version or a
/// newer one, which it also has when the player closed the screen on the same version again, or on
/// an older one. Only an install changes when the app was last updated.
fn really_installed(says: bool, before: Option<i64>, after: Option<i64>) -> bool {
    says && (after.is_none() || after != before)
}

/// Android's special permissions that Romora asks for up front. Always granted off Android.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Permissions {
    /// "Install unknown apps": Romora may open Android's install screen.
    pub install_apps: bool,
    /// "All files access": Romora may use a shared folder that emulators can read.
    pub all_files: bool,
    /// "Usage access": Romora sees a game it started leave the screen, so its saves sync
    /// straight away (launcher/game_watch.rs).
    #[serde(default)]
    pub usage_access: bool,
    /// Android: the device's shared storage, e.g. `/storage/emulated/0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<String>,
}

/// Romora's folder in shared storage (`Romora/`), which emulator apps open by path. `None`
/// off Android or until the player allows "All files access".
pub fn shared_root(app: &AppHandle) -> Option<std::path::PathBuf> {
    let p = native::permissions(app).map_err(|e| log::warn!("Could not read Android's permissions: {e}")).ok()?;
    let storage = p.storage.filter(|s| !s.is_empty())?;
    p.all_files.then(|| Path::new(&storage).join("Romora"))
}

/// Opens Android's settings screen for `kind` (`install_apps`, `all_files` or `usage_access`).
#[cfg(target_os = "android")]
pub fn open_android_permission(app: AppHandle, kind: String) -> Result<(), String> {
    if !matches!(kind.as_str(), "install_apps" | "all_files" | "usage_access") {
        return Err("Unknown permission".into());
    }
    native::open_permission(&app, &kind)
}

/// Opens Android's uninstall screen for an installed app and blocks until the player has closed
/// it, so call it off the async runtime. True when Android no longer has the app.
pub fn open_uninstaller(app: &AppHandle, package: &str) -> Result<bool, String> {
    native::open_uninstaller(app, package)
}

#[cfg(target_os = "android")]
mod native {
    use std::path::Path;

    use serde::{Deserialize, Serialize};
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    use super::AndroidApp;

    struct AndroidAppsPlugin(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::<Wry>::new("android-apps")
            .setup(|app, api| {
                let handle = api.register_android_plugin("dev.romora.app", "AndroidAppsPlugin")?;
                app.manage(AndroidAppsPlugin(handle));
                Ok(())
            })
            .build()
    }

    fn handle(app: &AppHandle) -> Result<&PluginHandle<Wry>, String> {
        app.try_state::<AndroidAppsPlugin>()
            .map(|state| &state.inner().0)
            .ok_or_else(|| "Android app bridge is not available".into())
    }

    #[derive(Serialize)]
    struct Packages<'a> {
        packages: &'a [String],
    }

    #[derive(Deserialize)]
    struct Installed {
        installed: Vec<AndroidApp>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Package<'a> {
        package_name: &'a str,
    }

    #[derive(Serialize)]
    struct Apk {
        path: String,
    }

    pub fn installed_packages(app: &AppHandle, packages: &[String]) -> Result<Vec<AndroidApp>, String> {
        let found: Installed = handle(app)?
            .run_mobile_plugin("installedPackages", Packages { packages })
            .map_err(|e| e.to_string())?;
        Ok(found.installed)
    }

    #[derive(Deserialize)]
    struct Icon {
        #[serde(default)]
        icon: Option<String>,
    }

    pub fn apk_icon(app: &AppHandle, apk: &Path) -> Result<Option<String>, String> {
        let found: Icon = handle(app)?
            .run_mobile_plugin("apkIcon", Apk { path: apk.to_string_lossy().into_owned() })
            .map_err(|e| e.to_string())?;
        Ok(found.icon)
    }

    pub fn apk_file(app: &AppHandle, apk: &Path) -> Result<super::ApkFile, String> {
        handle(app)?
            .run_mobile_plugin("apkPackage", Apk { path: apk.to_string_lossy().into_owned() })
            .map_err(|e| e.to_string())
    }

    pub fn apk_replaces(app: &AppHandle, apk: &Path) -> Result<Option<bool>, String> {
        #[derive(Deserialize)]
        struct Fits { #[serde(default)] replaces: Option<bool> }
        handle(app)?.run_mobile_plugin::<Fits>("apkReplaces", Apk { path: apk.to_string_lossy().into_owned() })
            .map(|r| r.replaces).map_err(|e| e.to_string())
    }

    pub fn patch_apk(app: &AppHandle, apk: &Path) -> Result<std::path::PathBuf, String> {
        #[derive(Deserialize)]
        struct Patched { path: std::path::PathBuf }
        handle(app)?.run_mobile_plugin::<Patched>("patchApk", Apk { path: apk.to_string_lossy().into_owned() })
            .map(|r| r.path).map_err(|e| e.to_string())
    }

    pub fn patch_tree(app: &AppHandle, package: &str) -> Result<Option<String>, String> {
        #[derive(Deserialize)]
        struct Tree { uri: Option<String> }
        handle(app)?.run_mobile_plugin::<Tree>("patchTree", Package { package_name: package })
            .map(|r| r.uri).map_err(|e| e.to_string())
    }

    #[derive(Deserialize)]
    struct InstallResult {
        #[serde(default)]
        installed: bool,
    }

    pub fn open_installer(app: &AppHandle, apk: &Path) -> Result<bool, String> {
        handle(app)?
            .run_mobile_plugin::<InstallResult>("installApk", Apk { path: apk.to_string_lossy().into_owned() })
            .map(|r| r.installed)
            .map_err(|e| e.to_string())
    }

    pub fn permissions(app: &AppHandle) -> Result<super::Permissions, String> {
        handle(app)?.run_mobile_plugin("permissions", ()).map_err(|e| e.to_string())
    }

    #[derive(Serialize)]
    struct Permission<'a> {
        kind: &'a str,
    }

    pub fn open_permission(app: &AppHandle, kind: &str) -> Result<(), String> {
        handle(app)?
            .run_mobile_plugin::<serde_json::Value>("openPermissionSettings", Permission { kind })
            .map(drop)
            .map_err(|e| e.to_string())
    }

    #[derive(Deserialize)]
    struct UninstallResult {
        #[serde(default)]
        removed: bool,
    }

    pub fn open_uninstaller(app: &AppHandle, package: &str) -> Result<bool, String> {
        handle(app)?
            .run_mobile_plugin::<UninstallResult>("uninstallPackage", Package { package_name: package })
            .map(|r| r.removed)
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "android")]
pub use native::plugin;

#[cfg(not(target_os = "android"))]
mod native {
    use std::path::Path;

    use tauri::AppHandle;

    use super::AndroidApp;

    pub fn apk_file(_app: &AppHandle, _apk: &Path) -> Result<super::ApkFile, String> {
        Ok(super::ApkFile::default())
    }

    pub fn apk_replaces(_app: &AppHandle, _apk: &Path) -> Result<Option<bool>, String> { Ok(None) }

    pub fn patch_apk(_app: &AppHandle, _apk: &Path) -> Result<std::path::PathBuf, String> {
        Err("APK save patching is Android only".into())
    }

    pub fn patch_tree(_app: &AppHandle, _package: &str) -> Result<Option<String>, String> { Ok(None) }

    pub fn apk_icon(_app: &AppHandle, _apk: &Path) -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn installed_packages(_app: &AppHandle, _packages: &[String]) -> Result<Vec<AndroidApp>, String> {
        Ok(Vec::new())
    }

    pub fn open_installer(_app: &AppHandle, _apk: &Path) -> Result<bool, String> {
        Err("Installing APKs is only for Android.".into())
    }

    pub fn permissions(_app: &AppHandle) -> Result<super::Permissions, String> {
        Ok(super::Permissions { install_apps: true, all_files: true, usage_access: true, storage: None })
    }

    pub fn open_uninstaller(_app: &AppHandle, _package: &str) -> Result<bool, String> {
        Err("Uninstalling apps is only for Android.".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_apk_must_be_signed_by_the_listed_developer() {
        let signers = vec!["aa11".to_string(), "bb22".to_string()];
        assert_eq!(super::signed_by(&signers, "BB22"), Some(true), "rotated keys count, case-blind");
        assert_eq!(super::signed_by(&signers, "cc33"), Some(false));
        assert_eq!(super::signed_by(&[], "cc33"), None, "unreadable: unknown, not refused");
    }

    use super::*;

    #[test]
    fn platform_installation_policy() {
        for (os, arch, expected) in [
            ("windows", "x86_64", Installation::Managed),
            ("linux", "x86_64", Installation::Managed),
            ("macos", "aarch64", Installation::Managed),
            ("android", "aarch64", Installation::Managed),
            ("ios", "aarch64", Installation::Unavailable),
        ] {
            assert_eq!(
                Installation::for_platform(&super::super::identity::from_os_arch(os, arch)),
                expected
            );
        }
    }

    #[test]
    fn closing_the_install_screen_installs_nothing() {
        assert!(really_installed(true, None, Some(5)), "new");
        assert!(really_installed(true, Some(5), Some(9)), "updated, or the same version again");
        assert!(!really_installed(true, Some(5), Some(5)), "closed on a version it already had");
        assert!(!really_installed(false, None, None) && !really_installed(false, Some(5), Some(5)));
        assert!(really_installed(true, None, None), "an app id Romora can't read: Android's word counts");
    }

    #[test]
    fn recognises_apks() {
        assert!(is_apk("Game.APK"));
        assert!(is_apk("app-release.apk"));
        assert!(!is_apk("Game.zip"));
        assert!(!is_apk("apk"));
    }
}
