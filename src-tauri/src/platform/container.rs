//! App container (Android, WhiteBox): emulator and port APKs installed into Romora's own
//! container instead of into Android, through `android-container/ContainerPlugin.kt`. Apps there
//! run as Romora, so the folders Android keeps private (and the shared storage they see, which
//! the container moves into Romora's own folder) are ones Romora can read and write: save sync
//! reaches every app without "All files access", pickers or Shizuku.
//!
//! Every Android build has the engine (`scripts/android-container.mjs`), and it runs unless the
//! player switches it off in Settings (`android_container`, on by default since syncing every
//! app's saves is the point); Romora restarts to apply a change. Off, or on other systems,
//! nothing here changes how Romora works.

#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::path::PathBuf;

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

/// The container's folders on this device.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Roots {
    /// What apps in the container see as shared storage (`/storage/emulated/0`).
    pub storage: PathBuf,
}

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("app-container")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            match _api.register_android_plugin("dev.romora.app", "ContainerPlugin") {
                Ok(handle) => {
                    _app.manage(native::Container(handle));
                }
                Err(e) => log::warn!("No app container in this build: {e}"),
            }
            Ok(())
        })
        .build()
}

/// Whether this build has the container at all.
pub fn available(app: &AppHandle) -> bool {
    native::available(app)
}

/// Whether new installs go into the container: the build has it and the player switched it on.
pub fn active(app: &AppHandle) -> bool {
    let settings = app.state::<crate::library::Library>().settings();
    available(app) && settings.android_container && !settings.android_patching
}

/// `active`, kept for code that has no app handle (what a catalog entry's saves support).
static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Notes whether the container is on, and keeps the engine's start switch in step with the
/// setting (it applies from the next start). Called at start and when the setting changes.
pub fn remember(app: &AppHandle) {
    super::patched::remember(app);
    ACTIVE.store(active(app), std::sync::atomic::Ordering::Relaxed);
    if available(app) {
        let on = active(app);
        if let Err(e) = native::set_enabled(app, on, false) {
            log::warn!("Could not save the app container switch: {e}");
        }
    }
}

/// Whether apps go into the container, so their own folders (`{app_files}`, `{app_data}`) are
/// Romora's to read.
pub fn is_active() -> bool {
    ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Android: an app's own folders in the container, or None when the app isn't in it.
pub fn app_folders(app: &AppHandle, package: &str) -> Option<AppFolders> {
    if !has(app, package) {
        return None;
    }
    let files = roots(app)?.storage.join("Android").join("data").join(package).join("files");
    let data = native::data_dir(app, package).map_err(|e| log::warn!("Could not read {package}'s data folder: {e}")).ok()?;
    Some(AppFolders { files, data })
}

/// The folders an app in the container keeps as its own, which Romora can read there.
#[derive(Debug, Clone)]
pub struct AppFolders {
    /// `Android/data/<package>/files` (`{app_files}`).
    pub files: PathBuf,
    /// `/data/data/<package>`, the app's private folder (`{app_data}`).
    pub data: PathBuf,
}

/// Installs a downloaded APK into the container. Returns its app id.
pub fn install(app: &AppHandle, apk: &std::path::Path) -> Result<String, String> {
    native::install(app, apk)
}

/// The app ids installed in the container, with their versions. Empty without one.
pub fn installed(app: &AppHandle) -> Vec<super::applications::AndroidApp> {
    if !available(app) {
        return Vec::new();
    }
    native::installed(app).unwrap_or_else(|e| {
        log::warn!("Could not list the app container's apps: {e}");
        Vec::new()
    })
}

/// Whether `package` lives in the container (so Romora starts it there and reads its folders).
pub fn has(app: &AppHandle, package: &str) -> bool {
    !package.is_empty() && installed(app).iter().any(|a| a.package == package)
}

/// The container's folders, or None without one.
pub fn roots(app: &AppHandle) -> Option<Roots> {
    if !available(app) {
        return None;
    }
    native::roots(app).map_err(|e| log::warn!("Could not read the app container's folders: {e}")).ok()
}

/// Removes an app from the container, with its folders.
pub fn uninstall(app: &AppHandle, package: &str) -> Result<(), String> {
    native::uninstall(app, package)
}

/// Whether an app in the container still runs: Some(false) once it has closed, None when
/// it isn't in the container (Android doesn't tell Romora about apps it runs itself).
pub fn running(app: &AppHandle, package: &str) -> Option<bool> {
    if !has(app, package) {
        return None;
    }
    native::running(app, package).map_err(|e| log::warn!("Could not ask whether {package} runs: {e}")).ok()
}

/// Starts an app in the container with the launch Romora would give Android.
/// EXPERIMENTAL: 20 s after a start, the device log goes into Romora's log, so "Report a bug"
/// shows why a contained app stayed on its splash or closed.
pub fn start(app: &AppHandle, intent: &crate::launcher::Intent) -> Result<(), String> {
    native::start(app, intent)?;
    let (app, package) = (app.clone(), intent.package.clone());
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(20));
        let running = native::running(&app, &package).ok();
        match native::log(&app) {
            Ok(text) => log::info!("container: {package} running={running:?} 20 s after start; device log:\n{text}"),
            Err(e) => log::warn!("container: could not read the device log: {e}"),
        }
    });
    Ok(())
}

/// The device's recent log, in builds with the container (None elsewhere).
pub fn device_log(app: &AppHandle) -> Option<String> {
    available(app).then(|| native::log(app).ok()).flatten()
}

/// Settings: whether this build has the container, and whether it's on.
#[derive(Debug, Clone, serde::Serialize)]
pub struct State {
    pub available: bool,
    pub on: bool,
}

#[tauri::command]
pub fn app_container(app: AppHandle) -> State {
    State { available: available(&app), on: app.state::<crate::library::Library>().settings().android_container }
}

#[tauri::command]
pub fn set_app_container(app: AppHandle, on: bool) -> Result<(), String> {
    let library = app.state::<crate::library::Library>();
    let before = library.settings();
    library.update_config(|c| {
        c.settings.android_container = on;
        if on { c.settings.android_patching = false; }
    })?;
    // The engine starts with the app: Romora restarts so the change applies now.
    if available(&app) {
        if let Err(e) = native::set_enabled(&app, on, true) {
            let _ = library.update_config(|c| {
                c.settings.android_container = before.android_container;
                c.settings.android_patching = before.android_patching;
            });
            return Err(e);
        }
    }
    remember(&app);
    Ok(())
}

#[cfg(target_os = "android")]
mod native {
    use std::collections::BTreeMap;
    use std::path::Path;

    use serde::{Deserialize, Serialize};
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Wry};

    use crate::platform::applications::AndroidApp;

    pub struct Container(pub PluginHandle<Wry>);

    fn handle(app: &AppHandle) -> Result<&PluginHandle<Wry>, String> {
        app.try_state::<Container>().map(|s| &s.inner().0).ok_or_else(|| "This build has no app container".into())
    }

    pub fn available(app: &AppHandle) -> bool {
        app.try_state::<Container>().is_some()
    }

    #[derive(Serialize)]
    struct Switch {
        on: bool,
        restart: bool,
    }

    pub fn set_enabled(app: &AppHandle, on: bool, restart: bool) -> Result<(), String> {
        handle(app)?.run_mobile_plugin::<serde_json::Value>("setEnabled", Switch { on, restart }).map(|_| ()).map_err(|e| e.to_string())
    }

    #[derive(Serialize)]
    struct Apk {
        path: String,
    }

    #[derive(Deserialize)]
    struct Installed {
        package: String,
    }

    pub fn install(app: &AppHandle, apk: &Path) -> Result<String, String> {
        let r: Installed = handle(app)?
            .run_mobile_plugin("install", Apk { path: apk.to_string_lossy().into_owned() })
            .map_err(|e| e.to_string())?;
        Ok(r.package)
    }

    #[derive(Deserialize)]
    struct Packages {
        installed: Vec<AndroidApp>,
    }

    pub fn installed(app: &AppHandle) -> Result<Vec<AndroidApp>, String> {
        let r: Packages = handle(app)?.run_mobile_plugin("packages", serde_json::json!({})).map_err(|e| e.to_string())?;
        Ok(r.installed)
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Package<'a> {
        package_name: &'a str,
    }

    pub fn uninstall(app: &AppHandle, package: &str) -> Result<(), String> {
        handle(app)?.run_mobile_plugin::<serde_json::Value>("uninstall", Package { package_name: package }).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn roots(app: &AppHandle) -> Result<super::Roots, String> {
        handle(app)?.run_mobile_plugin("info", serde_json::json!({})).map_err(|e| e.to_string())
    }

    #[derive(serde::Deserialize)]
    struct Running {
        running: bool,
    }

    #[derive(serde::Deserialize)]
    struct DataDir {
        path: std::path::PathBuf,
    }

    pub fn data_dir(app: &AppHandle, package: &str) -> Result<std::path::PathBuf, String> {
        handle(app)?.run_mobile_plugin::<DataDir>("dataDir", Package { package_name: package }).map(|d| d.path).map_err(|e| e.to_string())
    }

    pub fn running(app: &AppHandle, package: &str) -> Result<bool, String> {
        handle(app)?.run_mobile_plugin::<Running>("running", Package { package_name: package }).map(|r| r.running).map_err(|e| e.to_string())
    }

    #[derive(Deserialize)]
    struct Log {
        text: String,
    }

    pub fn log(app: &AppHandle) -> Result<String, String> {
        handle(app)?.run_mobile_plugin::<Log>("log", serde_json::json!({})).map(|l| l.text).map_err(|e| e.to_string())
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Start<'a> {
        package_name: &'a str,
        action: &'a str,
        activity: Option<&'a str>,
        data: Option<&'a str>,
        extras: BTreeMap<&'a str, &'a str>,
    }

    pub fn start(app: &AppHandle, i: &crate::launcher::Intent) -> Result<(), String> {
        let args = Start {
            package_name: &i.package,
            action: &i.action,
            activity: i.activity.as_deref(),
            data: i.data.as_deref(),
            extras: i.extras.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect(),
        };
        handle(app)?.run_mobile_plugin::<serde_json::Value>("start", args).map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(not(target_os = "android"))]
mod native {
    use std::path::Path;

    use tauri::AppHandle;

    use crate::platform::applications::AndroidApp;

    pub fn available(_app: &AppHandle) -> bool {
        false
    }
    pub fn set_enabled(_app: &AppHandle, _on: bool, _restart: bool) -> Result<(), String> {
        Err("The app container is Android only".into())
    }
    pub fn install(_app: &AppHandle, _apk: &Path) -> Result<String, String> {
        Err("The app container is Android only".into())
    }
    pub fn installed(_app: &AppHandle) -> Result<Vec<AndroidApp>, String> {
        Ok(Vec::new())
    }
    pub fn roots(_app: &AppHandle) -> Result<super::Roots, String> {
        Err("The app container is Android only".into())
    }
    pub fn uninstall(_app: &AppHandle, _package: &str) -> Result<(), String> {
        Err("The app container is Android only".into())
    }
    pub fn running(_app: &AppHandle, _package: &str) -> Result<bool, String> {
        Err("The app container is Android only".into())
    }
    pub fn data_dir(_app: &AppHandle, _package: &str) -> Result<std::path::PathBuf, String> {
        Err("The app container is Android only".into())
    }
    pub fn start(_app: &AppHandle, _i: &crate::launcher::Intent) -> Result<(), String> {
        Err("The app container is Android only".into())
    }
    pub fn log(_app: &AppHandle) -> Result<String, String> {
        Err("The app container is Android only".into())
    }
}
