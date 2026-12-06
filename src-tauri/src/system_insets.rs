//! How much of the screen the system bars cover (status bar, cutout, navigation bar), so the UI
//! can keep clear of them. Android's WebView reports env(safe-area-inset-*) as 0 when the app
//! draws edge to edge, so the real insets come from android/SystemInsetsPlugin.kt. Elsewhere
//! CSS env() already works and this answers zero.

use serde::{Deserialize, Serialize};

/// CSS pixels on each side.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Insets {
    #[serde(default)]
    pub top: f64,
    #[serde(default)]
    pub right: f64,
    #[serde(default)]
    pub bottom: f64,
    #[serde(default)]
    pub left: f64,
}

/// Async so it runs off the main thread, where the Android plugin answers.
#[tauri::command]
pub async fn system_insets(app: tauri::AppHandle) -> Insets {
    #[cfg(target_os = "android")]
    return native::insets(&app).unwrap_or_default();
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Insets::default()
    }
}

#[cfg(target_os = "android")]
mod native {
    use super::Insets;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    struct SystemInsetsPlugin(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::<Wry>::new("system-insets")
            .setup(|app, api| {
                let handle = api.register_android_plugin("dev.romora.app", "SystemInsetsPlugin")?;
                app.manage(SystemInsetsPlugin(handle));
                Ok(())
            })
            .build()
    }

    pub fn insets(app: &AppHandle) -> Result<Insets, String> {
        let plugin = app.try_state::<SystemInsetsPlugin>().ok_or("Android insets bridge is not available")?;
        plugin.inner().0.run_mobile_plugin("insets", ()).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "android")]
pub use native::plugin;

#[cfg(test)]
mod tests {
    use super::Insets;

    #[test]
    fn missing_sides_read_as_zero() {
        let insets: Insets = serde_json::from_str(r#"{"top": 24.5, "bottom": 48}"#).unwrap();
        assert_eq!(insets, Insets { top: 24.5, right: 0.0, bottom: 48.0, left: 0.0 });
    }
}
