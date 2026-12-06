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

/// An Android app that is installed, with its version name.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct AndroidApp {
    pub package: String,
    #[serde(default)]
    pub version: String,
}

/// Whether a downloaded file is an Android app to hand to Android's installer.
pub fn is_apk(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("apk"))
}

/// Which of `packages` are installed on this device. Always empty off Android.
pub fn installed_packages(app: &AppHandle, packages: &[String]) -> Vec<AndroidApp> {
    native::installed_packages(app, packages).unwrap_or_else(|e| {
        log::warn!("Could not ask Android which apps are installed: {e}");
        Vec::new()
    })
}

/// The app id inside a downloaded APK. `None` off Android or when Android can't read it.
pub fn apk_package(app: &AppHandle, apk: &Path) -> Option<String> {
    native::apk_package(app, apk).map_err(|e| log::warn!("Could not read the app id of {}: {e}", apk.display())).ok().flatten()
}

/// Opens Android's install screen for an APK the download queue fetched. Blocks until Android
/// has opened it (or the player answered the "Install unknown apps" prompt), so call it off
/// the async runtime.
pub fn open_installer(app: &AppHandle, apk: &Path) -> Result<(), String> {
    native::open_installer(app, apk)
}

/// Opens Android's uninstall screen for an installed app.
pub fn open_uninstaller(app: &AppHandle, package: &str) -> Result<(), String> {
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
    struct ApkPackage {
        package: Option<String>,
    }

    pub fn apk_package(app: &AppHandle, apk: &Path) -> Result<Option<String>, String> {
        let read: ApkPackage = handle(app)?
            .run_mobile_plugin("apkPackage", Apk { path: apk.to_string_lossy().into_owned() })
            .map_err(|e| e.to_string())?;
        Ok(read.package.filter(|p| !p.is_empty()))
    }

    pub fn open_installer(app: &AppHandle, apk: &Path) -> Result<(), String> {
        handle(app)?
            .run_mobile_plugin::<serde_json::Value>("installApk", Apk { path: apk.to_string_lossy().into_owned() })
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

    pub fn apk_package(_app: &AppHandle, _apk: &Path) -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn installed_packages(_app: &AppHandle, _packages: &[String]) -> Result<Vec<AndroidApp>, String> {
        Ok(Vec::new())
    }

    pub fn open_installer(_app: &AppHandle, _apk: &Path) -> Result<(), String> {
        Err("Installing APKs is only for Android.".into())
    }

    pub fn open_uninstaller(_app: &AppHandle, _package: &str) -> Result<(), String> {
        Err("Uninstalling apps is only for Android.".into())
    }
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
