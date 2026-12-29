//! Android boundary for sharing ROMs and handing a launch request to another app.

use super::spec::Intent;

/// The context a background check brought, where no window made one. Not handed to
/// `ndk_context`: tao does that when the window opens, and it may only be done once.
static BACKGROUND: std::sync::OnceLock<(jni::JavaVM, jni::objects::GlobalRef)> = std::sync::OnceLock::new();

/// Lets everything here work without Romora's window. `context`: the application's.
pub(crate) fn use_context(env: &mut jni::JNIEnv, context: &jni::objects::JObject) -> jni::errors::Result<()> {
    if BACKGROUND.get().is_none() {
        let _ = BACKGROUND.set((env.get_java_vm()?, env.new_global_ref(context)?));
    }
    Ok(())
}

fn with_android<T>(
    f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    use jni::objects::JObject;
    use jni::JavaVM;

    let (vm, context) = match BACKGROUND.get() {
        Some((vm, context)) => (vm.get_java_vm_pointer(), context.as_raw()),
        None => {
            let ctx = ndk_context::android_context();
            (ctx.vm().cast(), ctx.context().cast())
        }
    };
    // SAFETY: tao initialises the Android context before any Tauri command can run, and
    // `use_context` keeps its own; both the JavaVM and application context live as long as this
    // process.
    let vm = unsafe { JavaVM::from_raw(vm) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let context = unsafe { JObject::from_raw(context) };
    let outcome = f(&mut env, &context);
    if env.exception_check().unwrap_or(false) {
        let thrown = env.exception_occurred().ok();
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        // Name what Android threw, so a failure on a player's device says why.
        let reason = thrown
            .filter(|t| !t.is_null())
            .and_then(|t| env.call_method(&t, "toString", "()Ljava/lang/String;", &[]).ok())
            .and_then(|v| v.l().ok())
            .and_then(|s| env.get_string(&jni::objects::JString::from(s)).ok().map(String::from));
        return Err(match reason {
            Some(reason) => format!("Android refused the request ({reason})"),
            None => "Android refused the request".into(),
        });
    }
    outcome.map_err(|e| e.to_string())
}

/// One of Romora's own Kotlin classes: a native thread's default class loader doesn't see them.
fn romora_class<'a>(env: &mut jni::JNIEnv<'a>, context: &jni::objects::JObject, name: &str) -> jni::errors::Result<jni::objects::JClass<'a>> {
    use jni::objects::{JClass, JValue};

    let loader = env.call_method(context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
    let name = env.new_string(name)?;
    Ok(JClass::from(env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::from(&name)])?.l()?))
}

/// Share a ROM through Romora's FileProvider so another app can read it (android/RomShare.kt).
pub fn content_uri(path: &std::path::Path) -> Result<String, String> {
    use jni::objects::{JString, JValue};

    with_android(|env, context| {
        let text = env.new_string(path.to_string_lossy())?;
        let class = romora_class(env, context, "dev.romora.app.RomShare")?;
        let uri = env.call_static_method(
            &class, "contentUri",
            "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::from(context), JValue::from(&text)],
        )?.l()?;
        Ok(env.get_string(&JString::from(uri))?.into())
    }).map_err(|e| format!("Could not share {} with the emulator: {e}", path.display()))
}

/// Hand the game to Android. Success means the intent was accepted, not that the game exited.
pub fn start_intent(intent: &Intent) -> Result<(), String> {
    use jni::objects::JValue;

    with_android(|env, context| {
        let action = env.new_string(&intent.action)?;
        let i = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::from(&action)])?;
        if let Some(data) = &intent.data {
            let text = env.new_string(data)?;
            let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::from(&text)])?.l()?;
            env.call_method(&i, "setData", "(Landroid/net/Uri;)Landroid/content/Intent;", &[JValue::from(&uri)])?;
        }
        let package = env.new_string(&intent.package)?;
        match &intent.activity {
            Some(activity) => {
                let full = if activity.starts_with('.') { format!("{}{activity}", intent.package) } else { activity.clone() };
                let class = env.new_string(full)?;
                env.call_method(&i, "setClassName", "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;", &[JValue::from(&package), JValue::from(&class)])?;
            }
            None => { env.call_method(&i, "setPackage", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::from(&package)])?; }
        }
        for (k, v) in &intent.extras {
            let (k, v) = (env.new_string(k)?, env.new_string(v)?);
            env.call_method(&i, "putExtra", "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;", &[JValue::from(&k), JValue::from(&v)])?;
        }
        // NEW_TASK, CLEAR_TASK and read/write access to the shared content URI.
        const FLAGS: i32 = 0x1000_0000 | 0x0000_8000 | 0x0000_0001 | 0x0000_0002;
        env.call_method(&i, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(FLAGS)])?;
        // Over the game art when a handheld's two screens are in use (android/SecondScreen.kt).
        let class = romora_class(env, context, SECOND_SCREEN)?;
        env.call_static_method(&class, "startGame", "(Landroid/content/Context;Landroid/content/Intent;)V", &[JValue::from(context), JValue::from(&i)])?;
        Ok(())
    }).map_err(|_| format!("Android could not open {}. Is it installed?", intent.package))
}

/// Calls a static method of one of Romora's own classes: the context, then `args`. It answers
/// a string when `returns_string`, else nothing.
fn call_romora_static(class: &str, method: &str, args: &[&str], returns_string: bool) -> Result<Option<String>, String> {
    use jni::objects::{JObject, JString, JValue};

    with_android(|env, context| {
        let class = romora_class(env, context, class)?;
        let strings = args.iter().map(|a| env.new_string(a)).collect::<Result<Vec<_>, _>>()?;
        let mut values = vec![JValue::from(context)];
        values.extend(strings.iter().map(|s| JValue::from(s)));
        let returns = if returns_string { "Ljava/lang/String;" } else { "V" };
        let sig = format!("(Landroid/content/Context;{}){returns}", "Ljava/lang/String;".repeat(args.len()));
        let out = env.call_static_method(&class, method, sig, &values)?;
        if !returns_string {
            return Ok(None);
        }
        let out: JObject = out.l()?;
        if out.is_null() {
            return Ok(None);
        }
        Ok(Some(env.get_string(&JString::from(out))?.into()))
    })
}

/// Asks android/AppSaves.kt, which needs no window.
pub(crate) fn call_saves<T: serde::de::DeserializeOwned>(name: &str, args: serde_json::Value) -> Result<T, String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Reply {
        Ok(serde_json::Value),
        Error(String),
    }
    let reply = call_romora_static("dev.romora.app.AppSaves", "call", &[name, &args.to_string()], true)?.unwrap_or_default();
    match serde_json::from_str(&reply).map_err(|e| format!("Android's answer to {name} could not be read: {e}"))? {
        Reply::Ok(value) => serde_json::from_value(value).map_err(|e| format!("Android's answer to {name} could not be read: {e}")),
        Reply::Error(e) => Err(e),
    }
}

/// Has Android run the background save check now and then (android/SaveCheck.kt), or not.
pub(crate) fn schedule_save_check(on: bool) -> Result<(), String> {
    call_romora_static("dev.romora.app.SaveCheck", "schedule", &[if on { "true" } else { "false" }], false).map(drop)
}

/// Keeps Romora running to see games close (android/SaveWatchService.kt), or stops that.
pub(crate) fn watch_saves(on: bool) -> Result<(), String> {
    call_romora_static("dev.romora.app.SaveWatch", "set", &[if on { "true" } else { "false" }], false).map(drop)
}

const SECOND_SCREEN: &str = "dev.romora.app.SecondScreen";

/// Whether the game (or another app) covers the art on the other screen, so Romora getting the
/// focus doesn't mean the game closed. False when only one screen is in use.
pub fn game_in_front() -> bool {
    call_romora_static(SECOND_SCREEN, "gameInFront", &[], true).ok().flatten().is_some_and(|s| s == "true")
}

const GAME_WATCH: &str = "dev.romora.app.GameWatch";

/// Starts the game watch's foreground service (android/GameWatchService.kt) for a game.
/// `package`: the app to watch through Usage access; empty when Romora can't see it that way.
pub fn watch_start(game_id: &str, title: &str, package: &str) -> Result<(), String> {
    call_romora_static(GAME_WATCH, "start", &[game_id, title, package], false).map(drop)
}

/// What Usage access shows of the watched game: `open`, `left` (another app took the screen),
/// `back` (Romora did), `waiting` (not seen yet) or `unknown` (no Usage access).
pub fn watch_state(game_id: &str) -> String {
    call_romora_static(GAME_WATCH, "state", &[game_id], true).ok().flatten().unwrap_or_else(|| "unknown".into())
}

/// Stops the game watch, if it still watches this game.
pub fn watch_stop(game_id: &str) {
    if let Err(e) = call_romora_static(GAME_WATCH, "stop", &[game_id], false) {
        log::warn!("game {game_id}: could not stop the game watch: {e}");
    }
}

/// Whether Romora may see which app is on screen ("Usage access").
pub fn usage_access() -> bool {
    call_romora_static(GAME_WATCH, "usageAccess", &[], true).ok().flatten().is_some_and(|s| s == "true")
}
