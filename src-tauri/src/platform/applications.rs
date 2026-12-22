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
}

/// Whether a downloaded file is an Android app to hand to Android's installer.
pub fn is_apk(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("apk"))
}

/// The launcher icon inside a downloaded APK, as a PNG data URL. None off Android.
pub fn apk_icon(app: &AppHandle, apk: &Path) -> Option<String> {
    native::apk_icon(app, apk).map_err(|e| log::warn!("Could not read the icon of {}: {e}", apk.display())).ok().flatten()
}

/// Which of `packages` are installed on this device, in Android or in Romora's app container
/// (experimental; the container's copy wins). Always empty off Android.
///
/// With the container switched on, only apps in the container count: an emulator already
/// installed in Android would otherwise hide the container's own copy from the Store.
pub fn installed_packages(app: &AppHandle, packages: &[String]) -> Vec<AndroidApp> {
    let contained: Vec<AndroidApp> = super::container::installed(app).into_iter().filter(|a| packages.contains(&a.package)).collect();
    if super::container::active(app) {
        return contained;
    }
    let mut found = native::installed_packages(app, packages).unwrap_or_else(|e| {
        log::warn!("Could not ask Android which apps are installed: {e}");
        Vec::new()
    });
    found.retain(|a| !contained.iter().any(|c| c.package == a.package));
    found.extend(contained);
    found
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

pub(crate) fn patched_tree(app: &AppHandle, package: &str) -> Result<Option<String>, String> {
    native::patch_tree(app, package)
}

/// Whether an APK signed by `signers` comes from the developer whose certificate is
/// `expected`. Unknown when Android couldn't read the signature.
pub fn signed_by(signers: &[String], expected: &str) -> Option<bool> {
    (!signers.is_empty()).then(|| signers.iter().any(|s| s.eq_ignore_ascii_case(expected)))
}

/// Opens Android's install screen for an APK the download queue fetched and blocks until the
/// player has closed it, so call it off the async runtime. True when Android now has the APK's
/// version of the app; false when the player declined.
///
/// Experimental: with Romora's app container on, the APK goes into the container instead, with
/// no install screen and no permission. An app the container can't take is installed in
/// Android as usual, which asks for "Install unknown apps" only then.
pub fn open_installer(app: &AppHandle, apk: &Path) -> Result<bool, String> {
    use tauri::Manager;
    let package = apk_file(app, apk).package;
    let patched = package.as_deref().is_some_and(|p| super::patched::tree(app, p).ok().flatten().is_some());
    if app.state::<crate::library::Library>().settings().android_patching || patched {
        let output = native::patch_apk(app, apk)?;
        let result = native::open_installer(app, &output);
        let _ = std::fs::remove_file(output);
        return result;
    }
    if super::container::active(app) {
        match super::container::install(app, apk) {
            Ok(package) => {
                log::info!("{package} installed in Romora's app container");
                return Ok(true);
            }
            Err(e) => log::warn!("The app container could not take {}: {e}; installing it in Android", apk.display()),
        }
    }
    native::open_installer(app, apk)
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

/// Romora's shared folder as `package` sees it: inside the app container for an app installed
/// there (where Romora needs no permission to reach it), else [`shared_root`].
pub fn shared_root_for(app: &AppHandle, package: &str) -> Option<std::path::PathBuf> {
    if super::container::has(app, package) {
        let shared = super::container::roots(app)?.storage.join("Romora");
        return std::fs::create_dir_all(&shared).map(|_| shared).map_err(|e| log::warn!("Could not make the container's Romora folder: {e}")).ok();
    }
    shared_root(app)
}

#[tauri::command(async)]
pub fn android_permissions(app: AppHandle) -> Result<Permissions, String> {
    native::permissions(&app)
}

/// Opens Android's settings screen for `kind` (`install_apps`, `all_files` or `usage_access`).
#[tauri::command(async)]
pub fn open_android_permission(app: AppHandle, kind: String) -> Result<(), String> {
    if !matches!(kind.as_str(), "install_apps" | "all_files" | "usage_access") {
        return Err("Unknown permission".into());
    }
    native::open_permission(&app, &kind)
}

/// Opens Android's uninstall screen for an installed app.
pub fn open_uninstaller(app: &AppHandle, package: &str) -> Result<(), String> {
    if super::container::has(app, package) {
        return super::container::uninstall(app, package);
    }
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

    pub fn open_uninstaller(app: &AppHandle, package: &str) -> Result<(), String> {
        handle(app)?
            .run_mobile_plugin::<serde_json::Value>("uninstallPackage", Package { package_name: package })
            .map(drop)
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

    pub fn open_permission(_app: &AppHandle, _kind: &str) -> Result<(), String> {
        Err("These permissions are only for Android.".into())
    }

    pub fn open_uninstaller(_app: &AppHandle, _package: &str) -> Result<(), String> {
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
                Installation::for_platform(&super::super::from_os_arch(os, arch)),
                expected
            );
        }
    }

    #[test]
    fn recognises_apks() {
        assert!(is_apk("Game.APK"));
        assert!(is_apk("app-release.apk"));
        assert!(!is_apk("Game.zip"));
        assert!(!is_apk("apk"));
    }
}
