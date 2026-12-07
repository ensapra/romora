//! Android boundary for sharing ROMs and handing a launch request to another app.

use super::spec::Intent;

fn with_android<T>(
    f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    use jni::objects::JObject;
    use jni::JavaVM;

    let ctx = ndk_context::android_context();
    // SAFETY: tao initialises the Android context before any Tauri command can run; both
    // the JavaVM and application context live as long as this process.
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let context = unsafe { JObject::from_raw(ctx.context().cast()) };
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

/// Share a ROM through Romora's FileProvider so another app can read it.
pub fn content_uri(path: &std::path::Path) -> Result<String, String> {
    use jni::objects::{JClass, JObject, JString, JValue};

    with_android(|env, context| {
        let package = env.call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
        let package: String = env.get_string(&JString::from(package))?.into();
        let authority = env.new_string(format!("{package}.fileprovider"))?;
        let text = env.new_string(path.to_string_lossy())?;
        let file = env.new_object("java/io/File", "(Ljava/lang/String;)V", &[JValue::from(&text)])?;
        // App classes are not visible to a native thread's default class loader.
        let loader = env.call_method(context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string("androidx.core.content.FileProvider")?;
        let class = env.call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::from(&name)])?.l()?;
        let uri = env.call_static_method(
            &JClass::from(class), "getUriForFile",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/io/File;)Landroid/net/Uri;",
            &[JValue::from(context), JValue::from(&authority), JValue::from(&file)],
        )?.l()?;
        let text: JObject = env.call_method(&uri, "toString", "()Ljava/lang/String;", &[])?.l()?;
        Ok(env.get_string(&JString::from(text))?.into())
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
        env.call_method(context, "startActivity", "(Landroid/content/Intent;)V", &[JValue::from(&i)])?;
        Ok(())
    }).map_err(|_| format!("Android could not open {}. Is it installed?", intent.package))
}
