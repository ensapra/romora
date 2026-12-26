//! Handhelds with two screens, such as the AYN Thor: Romora on one, the picked game's art on the
//! other, where games open too. android/SecondScreen.kt does the work; this hands it the
//! pictures, from Romora's cache. Everywhere else there is no second screen.

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

/// The screen with the game art. `Main` is Android's default display: the Thor's top screen.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtScreen {
    Main,
    Second,
    /// Both screens aren't used: Romora stays where it was opened.
    #[default]
    Off,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecondScreen {
    /// This device has a second screen now.
    pub available: bool,
    pub art_on: ArtScreen,
}

/// The page's width in pixels and its screen's density. Zero where the page needs no help.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScreenFit {
    pub width: f64,
    pub density: f64,
}

/// The game to show: web addresses for the pictures, `id` for the cover Romora keeps.
#[derive(Debug, Deserialize)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub struct GameArt {
    id: String,
    title: String,
    line: String,
    wallpaper: Option<String>,
    cover: Option<String>,
}

// Async, so they run off the main thread, where the Android plugin answers.

#[tauri::command]
pub async fn second_screen(app: AppHandle) -> SecondScreen {
    #[cfg(target_os = "android")]
    return native::state(&app).unwrap_or_default();
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        SecondScreen::default()
    }
}

#[tauri::command]
pub async fn screen_fit(app: AppHandle) -> ScreenFit {
    #[cfg(target_os = "android")]
    return native::screen_fit(&app).unwrap_or_default();
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        ScreenFit::default()
    }
}

#[tauri::command]
pub async fn set_art_screen(app: AppHandle, screen: ArtScreen) -> Result<(), String> {
    #[cfg(target_os = "android")]
    return native::set_art_on(&app, screen);
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, screen);
        Err("This device has one screen".into())
    }
}

#[tauri::command]
pub async fn show_game_art(app: AppHandle, art: GameArt) -> Result<(), String> {
    #[cfg(target_os = "android")]
    return native::show(&app, art).await;
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, art);
        Ok(())
    }
}

/// Brings the art back over whatever covers it: the player is done with the game.
#[tauri::command]
pub async fn raise_game_art(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "android")]
    return native::raise(&app);
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(())
    }
}

/// Nothing covers the art any more. Romora may have had the focus all along, so this ends the
/// game's session like Romora's return does on one screen.
#[tauri::command]
pub async fn game_art_back(app: AppHandle) {
    crate::launcher::on_focus_changed(&app, true);
}

#[cfg(target_os = "android")]
mod native {
    use std::sync::atomic::{AtomicU64, Ordering};

    use serde::Serialize;
    use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    use super::{ArtScreen, GameArt, ScreenFit, SecondScreen};
    use crate::library::Library;
    use crate::web_pictures;

    struct SecondScreenPlugin(PluginHandle<Wry>);

    pub fn plugin() -> TauriPlugin<Wry> {
        Builder::<Wry>::new("second-screen")
            .setup(|app, api| {
                let handle = api.register_android_plugin("dev.romora.app", "SecondScreenPlugin")?;
                app.manage(SecondScreenPlugin(handle));
                Ok(())
            })
            .build()
    }

    fn run<T: serde::de::DeserializeOwned>(app: &AppHandle, command: &str, args: impl Serialize) -> Result<T, String> {
        let plugin = app.try_state::<SecondScreenPlugin>().ok_or("The second screen bridge is not available")?;
        plugin.inner().0.run_mobile_plugin(command, args).map_err(|e| e.to_string())
    }

    pub fn state(app: &AppHandle) -> Result<SecondScreen, String> {
        run(app, "state", ())
    }

    pub fn screen_fit(app: &AppHandle) -> Result<ScreenFit, String> {
        run(app, "screenFit", ())
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct ArtOn {
        art_on: ArtScreen,
    }

    pub fn set_art_on(app: &AppHandle, art_on: ArtScreen) -> Result<(), String> {
        run::<serde_json::Value>(app, "setArtOn", ArtOn { art_on }).map(drop)
    }

    pub fn raise(app: &AppHandle) -> Result<(), String> {
        run::<serde_json::Value>(app, "raise", ()).map(drop)
    }

    #[derive(Serialize)]
    struct Picture {
        title: String,
        line: String,
        wallpaper: Option<String>,
        cover: Option<String>,
    }

    /// Counts what was asked, so a slow download never replaces the game picked after it.
    static ASKED: AtomicU64 = AtomicU64::new(0);

    pub async fn show(app: &AppHandle, art: GameArt) -> Result<(), String> {
        let asked = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
        let dir = app.state::<Library>().covers_dir();
        let web = async |url: Option<String>| web_pictures::file(&dir, &url?).await.map(|f| f.to_string_lossy().into_owned());
        let wallpaper = web(art.wallpaper).await;
        // The cover only shows without a wallpaper.
        let cover = if wallpaper.is_some() {
            None
        } else {
            let own = crate::library::game_cover(app.state::<Library>(), art.id, Some(crate::sources::artwork::ArtSize::Large)).await.ok().flatten();
            if own.is_some() { own } else { web(art.cover).await }
        };
        if ASKED.load(Ordering::Relaxed) != asked {
            return Ok(());
        }
        run::<serde_json::Value>(app, "show", Picture { title: art.title, line: art.line, wallpaper, cover }).map(drop)
    }
}

#[cfg(target_os = "android")]
pub use native::plugin;

#[cfg(test)]
mod tests {
    use super::{ArtScreen, SecondScreen};

    #[test]
    fn reads_what_the_android_side_answers() {
        let s: SecondScreen = serde_json::from_str(r#"{"available": true, "art_on": "main"}"#).unwrap();
        assert_eq!(s, SecondScreen { available: true, art_on: ArtScreen::Main });
        assert_eq!(serde_json::to_string(&ArtScreen::Second).unwrap(), r#""second""#);
        assert_eq!(SecondScreen::default().art_on, ArtScreen::Off);
    }
}
