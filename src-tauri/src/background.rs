//! Save sync without Romora's window (Android, Settings › Saves › Check in the background).
//!
//! Tauri only exists on Android once the window opens, so nothing on the way of a save's sync may
//! need it: it works with [`Core`], which there is one of in the process. Whichever comes first
//! makes it, the window (lib.rs) or the background check (android/SaveCheck.kt), and the other
//! joins it: two would write over each other's play records and sign-in.

use std::path::PathBuf;
use std::sync::OnceLock;

use tauri::{AppHandle, Manager};

use crate::launcher::Launcher;
use crate::library::Library;

/// Where Romora keeps its own files.
#[derive(Clone)]
pub struct Dirs {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl Dirs {
    pub fn of(app: &AppHandle) -> tauri::Result<Self> {
        let paths = app.path();
        Ok(Self { config: paths.app_config_dir()?, data: paths.app_data_dir()?, cache: paths.app_cache_dir()? })
    }
}

/// What syncing a save needs of Romora. The window, when there is one, is `library.app()`.
#[derive(Clone)]
pub struct Core {
    pub library: Library,
    pub launcher: Launcher,
}

impl Core {
    /// The one of this process.
    pub fn shared(dirs: &Dirs) -> &'static Self {
        static SHARED: OnceLock<Core> = OnceLock::new();
        SHARED.get_or_init(|| Self {
            library: Library::new(dirs, crate::secrets::open(&dirs.config)),
            launcher: Launcher::new(&dirs.data),
        })
    }

    pub fn of(app: &AppHandle) -> Self {
        Self { library: app.state::<Library>().inner().clone(), launcher: app.state::<Launcher>().inner().clone() }
    }
}

/// The settings page: whether this device can check in the background, and whether it does.
#[derive(serde::Serialize)]
pub struct State {
    available: bool,
    on: bool,
}

#[tauri::command]
pub fn background_saves(lib: tauri::State<'_, Library>) -> State {
    State { available: cfg!(target_os = "android"), on: lib.settings().background_saves }
}

#[tauri::command]
pub fn set_background_saves(lib: tauri::State<'_, Library>, on: bool) -> Result<(), String> {
    schedule(on)?;
    lib.update_config(|c| c.settings.background_saves = on)
}

/// Asks Android to run the check now and then, or to stop.
pub fn schedule(on: bool) -> Result<(), String> {
    #[cfg(target_os = "android")]
    return crate::launcher::android::schedule_save_check(on);
    #[cfg(not(target_os = "android"))]
    { let _ = on; Ok(()) }
}

/// One background check. Returns the games whose saves the player has to decide about, by name.
#[cfg(target_os = "android")]
fn check(dirs: &Dirs) -> Vec<String> {
    crate::logging::init(dirs.data.join("logs"));
    let core = Core::shared(dirs);
    if !core.library.settings().background_saves {
        return Vec::new();
    }
    if core.library.app().is_none() {
        // The window does these itself when it opens.
        crate::platform::patched::remember(&core.library);
        crate::addons::Addons::open(core.library.clone(), dirs);
    }
    tauri::async_runtime::block_on(crate::launcher::check_saves_now(core))
}

/// `SaveCheck.check` (android/SaveCheck.kt), on a thread of its own.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dev_romora_app_SaveCheck_check<'a>(
    mut env: jni::JNIEnv<'a>,
    _this: jni::objects::JObject<'a>,
    context: jni::objects::JObject<'a>,
    data_dir: jni::objects::JString<'a>,
    cache_dir: jni::objects::JString<'a>,
) -> jni::sys::jstring {
    // A panic must not cross into Java: it would end the app.
    let asks = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> jni::errors::Result<Vec<String>> {
        crate::launcher::android::use_context(&mut env, &context)?;
        let data = PathBuf::from(String::from(env.get_string(&data_dir)?));
        let cache = PathBuf::from(String::from(env.get_string(&cache_dir)?));
        Ok(check(&Dirs { config: data.clone(), data, cache }))
    }));
    let asks = match asks {
        Ok(Ok(asks)) => asks,
        Ok(Err(e)) => {
            log::error!("The background save check could not start: {e}");
            Vec::new()
        }
        Err(_) => Vec::new(),
    };
    env.new_string(serde_json::to_string(&asks).unwrap_or_else(|_| "[]".into())).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
