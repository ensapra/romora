//! Host identity and capabilities shared by the UI and native services.
pub mod applications;
pub mod device;

mod identity;
pub mod storage;

pub use identity::{AppUpdates, Capabilities, HostOs, PlatformInfo, SessionCompletion, current, from_os_arch};

/// Shows a folder in the file manager. Android has no way to hand another app a folder in
/// Romora's private storage, so there it is an error and the UI hides the button.
pub fn open_folder(app: &tauri::AppHandle, dir: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        let _ = (app, dir);
        Err("Opening folders isn't available on Android.".into())
    }
    #[cfg(not(target_os = "android"))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
    }
}
