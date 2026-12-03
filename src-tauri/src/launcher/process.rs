//! Starting the game: a child process on desktop, an intent to another app on Android.

use super::spec;

/// Starts a desktop program and blocks until it exits.
#[cfg(not(target_os = "android"))]
pub fn run_and_wait(cmd: &spec::Command) -> Result<std::process::ExitStatus, String> {
    let name = cmd.program.file_name().unwrap_or_default().to_string_lossy().into_owned();
    // Unpacked zips and AppImages may have lost their execute bit.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = cmd.program.metadata() {
            let mode = meta.permissions().mode();
            if mode & 0o111 == 0 {
                let _ = std::fs::set_permissions(&cmd.program, std::fs::Permissions::from_mode(mode | 0o755));
            }
        }
    }
    let mut child = std::process::Command::new(&cmd.program)
        .args(&cmd.args)
        .envs(cmd.env.iter().map(|(k, v)| (k, v)))
        .current_dir(&cmd.cwd)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start {name}: {e}"))?;
    child.wait().map_err(|e| format!("Lost track of {name}: {e}"))
}

/// Runs `f` with a JNI environment and the application context, turning a Java exception
/// into an error.
#[cfg(target_os = "android")]
fn with_android<T>(
    f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    use jni::objects::JObject;
    use jni::JavaVM;

    let ctx = ndk_context::android_context();
    // SAFETY: tao initialises the Android context with the app's JavaVM and application
    // context before any Tauri command can run, and both live as long as the process.
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let context = unsafe { JObject::from_raw(ctx.context().cast()) };
    let outcome = f(&mut env, &context);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        return Err("Android refused the request".into());
    }
    outcome.map_err(|e| e.to_string())
}

/// A `content://` link to a file through Romora's FileProvider, which the app the game is
/// handed to may read for as long as it runs. Emulator apps cannot open Romora's own
/// folders directly. See `scripts/android-setup.mjs` for the folders it may share.
#[cfg(target_os = "android")]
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
        let class = env
            .call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::from(&name)])?
            .l()?;
        let class = JClass::from(class);
        let uri = env
            .call_static_method(
                &class,
                "getUriForFile",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/io/File;)Landroid/net/Uri;",
                &[JValue::from(context), JValue::from(&authority), JValue::from(&file)],
            )?
            .l()?;
        let text: JObject = env.call_method(&uri, "toString", "()Ljava/lang/String;", &[])?.l()?;
        Ok(env.get_string(&JString::from(text))?.into())
    })
    .map_err(|e| format!("Could not share {} with the emulator: {e}", path.display()))
}

/// Hands the game to another Android app. Returns once Android accepted the intent; the
/// session ends when Romora comes back to the front.
#[cfg(target_os = "android")]
pub fn start_intent(intent: &spec::Intent) -> Result<(), String> {
    use jni::objects::JValue;

    with_android(|env, context| {
        let action = env.new_string(&intent.action)?;
        let i = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::from(&action)])?;
        if let Some(data) = &intent.data {
            let text = env.new_string(data)?;
            let uri = env
                .call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::from(&text)])?
                .l()?;
            env.call_method(&i, "setData", "(Landroid/net/Uri;)Landroid/content/Intent;", &[JValue::from(&uri)])?;
        }
        let package = env.new_string(&intent.package)?;
        match &intent.activity {
            Some(activity) => {
                let full = if activity.starts_with('.') { format!("{}{activity}", intent.package) } else { activity.clone() };
                let class = env.new_string(full)?;
                env.call_method(
                    &i,
                    "setClassName",
                    "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                    &[JValue::from(&package), JValue::from(&class)],
                )?;
            }
            None => {
                env.call_method(&i, "setPackage", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::from(&package)])?;
            }
        }
        for (k, v) in &intent.extras {
            let (k, v) = (env.new_string(k)?, env.new_string(v)?);
            env.call_method(
                &i,
                "putExtra",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::from(&k), JValue::from(&v)],
            )?;
        }
        // NEW_TASK (needed from the application context), CLEAR_TASK (start the game fresh
        // rather than resume the emulator's last screen), and read and write access to the
        // content:// link, so the emulator can open the ROM and keep its saves beside it.
        const FLAGS: i32 = 0x1000_0000 | 0x0000_8000 | 0x0000_0001 | 0x0000_0002;
        env.call_method(&i, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(FLAGS)])?;
        env.call_method(context, "startActivity", "(Landroid/content/Intent;)V", &[JValue::from(&i)])?;
        Ok(())
    })
    .map_err(|_| format!("Android could not open {}. Is it installed?", intent.package))
}
