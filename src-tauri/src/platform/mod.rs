//! Host identity and capabilities shared by the UI and native services.
pub mod applications;
pub mod container;
pub mod patched;
pub mod device;

mod identity;
pub mod storage;

pub use identity::{AppUpdates, Capabilities, HostOs, PlatformInfo, SessionCompletion, current, from_os_arch};

/// Shows a folder in the file manager. On Android: in the Files app, Romora's own folders
/// through its documents provider (FoldersPlugin.kt, RomoraDocumentsProvider.kt).
pub fn open_folder(app: &tauri::AppHandle, dir: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        folders::open(app, dir)
    }
    #[cfg(not(target_os = "android"))]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "android")]
pub mod folders {
    use serde::Serialize;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    struct Plugin(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::<Wry>::new("folders")
            .setup(|app, api| {
                let handle = api.register_android_plugin("dev.romora.app", "FoldersPlugin")?;
                app.manage(Plugin(handle));
                Ok(())
            })
            .build()
    }

    #[derive(Serialize)]
    struct Args {
        path: String,
    }

    pub fn open(app: &AppHandle, dir: &std::path::Path) -> Result<(), String> {
        let plugin = app.try_state::<Plugin>().ok_or("The Files app bridge is not available")?;
        plugin
            .0
            .run_mobile_plugin::<serde_json::Value>("openFolder", Args { path: dir.to_string_lossy().into_owned() })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
