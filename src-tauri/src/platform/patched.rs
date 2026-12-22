//! Opt-in native Android installs with a small, authenticated save provider.
use tauri::{AppHandle, Manager};
use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn remember(app: &AppHandle) {
    ENABLED.store(cfg!(target_os = "android") && app.state::<crate::library::Library>().settings().android_patching, Ordering::Relaxed);
}

pub fn is_active() -> bool { ENABLED.load(Ordering::Relaxed) }

pub fn tree(app: &AppHandle, package: &str) -> Result<Option<String>, String> {
    super::applications::patched_tree(app, package)
}

#[tauri::command]
pub fn app_patching(app: AppHandle) -> super::container::State {
    super::container::State {
        available: cfg!(target_os = "android"),
        on: app.state::<crate::library::Library>().settings().android_patching,
    }
}

#[tauri::command]
pub fn set_app_patching(app: AppHandle, on: bool) -> Result<(), String> {
    if !cfg!(target_os = "android") { return Err("APK save patching is Android only".into()); }
    let library = app.state::<crate::library::Library>();
    let previous = library.settings().android_patching;
    library.update_config(|c| c.settings.android_patching = on)?;
    remember(&app);
    if on {
        // Stop WhiteBox at the next start, and restart now to release its processes.
        if let Err(e) = super::container::set_app_container(app.clone(), false) {
            library.update_config(|c| c.settings.android_patching = previous)?;
            remember(&app);
            return Err(e);
        }
    }
    Ok(())
}
