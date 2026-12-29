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

/// Has Android keep Romora running to see games close (android/SaveWatchService.kt) and check now
/// and then for what that missed; or stop both while there is nothing to sync: no RomM, or no
/// game played through Romora yet.
pub fn apply(core: &Core) {
    #[cfg(target_os = "android")]
    {
        use crate::launcher::android::{schedule_save_check, watch_saves};
        let on = core.library.saves_on_romm() && !core.launcher.records.choices().is_empty();
        if let Err(e) = schedule_save_check(on).and_then(|()| watch_saves(on)) {
            log::warn!("The background save check could not be set up: {e}");
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = core;
}

/// [`Core`], ready to use with or without the window.
#[cfg(target_os = "android")]
fn open(dirs: &Dirs) -> &'static Core {
    crate::logging::init(dirs.data.join("logs"));
    let core = Core::shared(dirs);
    if core.library.app().is_none() {
        // The window does these itself when it opens.
        static ADDONS: OnceLock<crate::addons::Addons> = OnceLock::new();
        crate::platform::patched::remember(&core.library);
        let addons = ADDONS.get_or_init(|| crate::addons::Addons::open(core.library.clone(), dirs));
        if crate::catalog::all().is_empty() {
            // Android cleared the cache it is kept in.
            tauri::async_runtime::block_on(addons.refresh_due(true));
        }
    }
    core
}

/// One background check. `closed`: a game just left the screen, or the device was locked.
/// Returns the games whose saves the player has to decide about, by name.
#[cfg(target_os = "android")]
fn check(dirs: &Dirs, closed: bool) -> Vec<String> {
    tauri::async_runtime::block_on(crate::launcher::check_saves_now(open(dirs), closed))
}

/// The apps games are played in, by Android app id.
#[cfg(target_os = "android")]
fn apps(dirs: &Dirs) -> Vec<String> {
    let core = open(dirs);
    let choices: std::collections::BTreeSet<String> = core.launcher.records.choices().into_iter().map(|(_, program)| program).collect();
    let installed = crate::apps::installed(&core.library).unwrap_or_default();
    installed.into_iter().filter(|i| choices.contains(&i.id) && !i.package.is_empty()).map(|i| i.package).collect()
}

/// `SaveCheck.check` (android/SaveCheck.kt), on a thread of its own.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_romora_app_SaveCheck_check<'a>(
    env: jni::JNIEnv<'a>,
    _this: jni::objects::JObject<'a>,
    context: jni::objects::JObject<'a>,
    data_dir: jni::objects::JString<'a>,
    cache_dir: jni::objects::JString<'a>,
    closed: jni::sys::jboolean,
) -> jni::sys::jstring {
    answer(env, &context, &data_dir, &cache_dir, |dirs| check(dirs, closed != 0))
}

/// `SaveCheck.apps` (android/SaveCheck.kt), on a thread of its own.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_romora_app_SaveCheck_apps<'a>(
    env: jni::JNIEnv<'a>,
    _this: jni::objects::JObject<'a>,
    context: jni::objects::JObject<'a>,
    data_dir: jni::objects::JString<'a>,
    cache_dir: jni::objects::JString<'a>,
) -> jni::sys::jstring {
    answer(env, &context, &data_dir, &cache_dir, apps)
}

/// Runs `f` for a call from Kotlin and answers its list as JSON; an empty one if it failed.
#[cfg(target_os = "android")]
fn answer(
    mut env: jni::JNIEnv,
    context: &jni::objects::JObject,
    data_dir: &jni::objects::JString,
    cache_dir: &jni::objects::JString,
    f: impl FnOnce(&Dirs) -> Vec<String>,
) -> jni::sys::jstring {
    // A panic must not cross into Java: it would end the app.
    let list = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> jni::errors::Result<Vec<String>> {
        crate::launcher::android::use_context(&mut env, context)?;
        let data = PathBuf::from(String::from(env.get_string(data_dir)?));
        let cache = PathBuf::from(String::from(env.get_string(cache_dir)?));
        Ok(f(&Dirs { config: data.clone(), data, cache }))
    }));
    let list = match list {
        Ok(Ok(list)) => list,
        Ok(Err(e)) => {
            log::error!("The background save check could not start: {e}");
            Vec::new()
        }
        Err(_) => Vec::new(),
    };
    env.new_string(serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
