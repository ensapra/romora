//! Save sync for Android apps. Android keeps an app's own folders to itself, so Romora adds a
//! small save bridge (a document provider only Romora may use) to each app it installs and signs
//! the result with a key made on this device: android-patch/, docs/android-patching.md.
//!
//! On unless the player switches it off in Settings › Store. It needs Android 8; older devices
//! install apps as they come.
//!
//! Android only updates an app with one signed by the same key, so a copy from anywhere else has
//! to be uninstalled before Romora can install its own. Romora says so before downloading and
//! never touches that copy by itself; playing with it keeps working.
//!
//! With the bridge off, apps install as their developers signed them. Whether that key is the
//! installed copy's shows only in the downloaded APK, so `clashes` asks right before the install.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager};

use super::applications;
use crate::apps::Uninstalled;
use crate::library::Library;
use crate::locks::MutexExt;

/// The first Android version the save bridge runs on (Android 8).
const MIN_API: u32 = 26;

/// Whether installs are patched, kept for code that has no app handle (what a catalog entry's
/// saves support).
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Notes whether new installs are patched. Called at start and when the setting changes.
pub fn remember(app: &AppHandle) {
    let on = app.state::<Library>().settings().android_patching;
    ACTIVE.store(on && super::device::android_at_least(MIN_API), Ordering::Relaxed);
}

/// Whether apps are installed with the save bridge.
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// The document tree `package`'s saves are reached through, when Romora installed it with the
/// save bridge.
pub fn tree(app: &AppHandle, package: &str) -> Result<Option<String>, String> {
    if package.is_empty() {
        return Ok(None);
    }
    applications::patched_tree(app, package)
}

/// Whether an installed app has to be uninstalled before Romora can install or update it.
fn blocked(active: bool, installed: bool, patched: bool) -> bool {
    active && installed && !patched
}

/// Whether the installed copy of `package` came from somewhere else, so Romora can't replace it.
pub fn is_foreign(app: &AppHandle, package: &str) -> Result<bool, String> {
    let installed = !package.is_empty() && !applications::installed_packages(app, &[package.to_string()]).is_empty();
    Ok(blocked(is_active(), installed, tree(app, package)?.is_some()))
}

/// The app id inside each downloaded APK that `clashes` stopped, by catalog id: the copy to
/// uninstall, also when the catalog names another app id or none.
static CLASHED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// Whether Android would refuse `apk`, downloaded for catalog entry `id`, over the copy of
/// `package` installed now.
pub fn clashes(app: &AppHandle, id: &str, package: &str, apk: &Path) -> Result<bool, String> {
    // Installed with the save bridge: Romora signs it with its own key.
    let bridged = is_active() || tree(app, package)?.is_some();
    let clash = if bridged { is_foreign(app, package)? } else { refused(applications::replaces_installed(app, apk)) };
    let mut clashed = CLASHED.locked();
    if clash {
        clashed.insert(id.to_string(), package.to_string());
    } else {
        clashed.remove(id);
    }
    Ok(clash)
}

/// Only a signature that is known to differ stops an install.
fn refused(replaces: Option<bool>) -> bool {
    replaces == Some(false)
}

/// Refuses to install `name` over a copy from somewhere else.
pub fn check_replaceable(app: &AppHandle, package: &str, name: &str) -> Result<(), String> {
    match is_foreign(app, package)? {
        true => Err(format!(
            "The {name} on this device isn't Romora's own copy, so Android won't let Romora replace it. Back up its saves, uninstall it, then install it from Romora again."
        )),
        false => Ok(()),
    }
}

/// `check_replaceable` for catalog entry `id`, before anything is downloaded for it.
pub fn check_entry(app: &AppHandle, id: &str, name: &str) -> Result<(), String> {
    if !is_active() {
        return Ok(());
    }
    match crate::apps::android_package(app, id) {
        Some(package) => check_replaceable(app, &package, name),
        None => Ok(()),
    }
}

/// Settings › Store: whether this device can use the save bridge, and whether it's on.
#[derive(Debug, Clone, serde::Serialize)]
pub struct State {
    pub available: bool,
    pub on: bool,
}

#[tauri::command]
pub fn app_patching(app: AppHandle) -> State {
    State { available: super::device::android_at_least(MIN_API), on: app.state::<Library>().settings().android_patching }
}

#[tauri::command]
pub fn set_app_patching(app: AppHandle, on: bool) -> Result<(), String> {
    app.state::<Library>().update_config(|c| c.settings.android_patching = on)?;
    remember(&app);
    Ok(())
}

/// Whether catalog entry `id` is installed from somewhere else and has to be uninstalled before
/// Romora can install or update it. The UI asks before every install.
#[tauri::command(async)]
pub fn needs_reinstall(app: AppHandle, id: String) -> Result<bool, String> {
    if !is_active() {
        return Ok(false);
    }
    crate::apps::android_package(&app, &id).map_or(Ok(false), |package| is_foreign(&app, &package))
}

/// Opens Android's uninstall screen for a copy `needs_reinstall` or `clashes` found. What its games saved where Romora can reach it comes back
/// first (`anyway`: see `apps::uninstall_app`); the dialog has said that the rest goes.
#[tauri::command]
pub async fn uninstall_for_reinstall(app: AppHandle, id: String, anyway: bool) -> Result<Uninstalled, String> {
    let games = match crate::launcher::collect_before_uninstall(&app, &id, false, anyway).await {
        Ok(games) => games,
        Err(why) => return Ok(Uninstalled::WouldLose { why }),
    };
    let handle = app.clone();
    let clashed = CLASHED.locked().get(&id).cloned();
    let gone = tauri::async_runtime::spawn_blocking(move || {
        clashed.or_else(|| crate::apps::android_package(&handle, &id)).map_or(Ok(true), |package| applications::open_uninstaller(&handle, &package))
    })
        .await
        .map_err(|e| e.to_string())??;
    if !gone {
        return Ok(Uninstalled::Kept);
    }
    crate::launcher::after_uninstall(&app, games);
    Ok(Uninstalled::Gone)
}

#[cfg(test)]
mod tests {
    use super::{blocked, refused};

    #[test]
    fn only_a_signature_known_to_differ_stops_an_install() {
        assert!(refused(Some(false)));
        assert!(!refused(Some(true)), "the same developer's update");
        assert!(!refused(None), "not installed, or unreadable: Android's own screen decides");
    }

    #[test]
    fn only_an_installed_copy_from_elsewhere_blocks_an_install() {
        assert!(blocked(true, true, false), "an official copy");
        assert!(!blocked(true, true, true), "Romora's own copy updates in place");
        assert!(!blocked(true, false, false), "nothing installed yet");
        assert!(!blocked(false, true, false), "switched off: official copies update normally");
    }
}
