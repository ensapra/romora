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
        .current_dir(&cmd.cwd)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start {name}: {e}"))?;
    child.wait().map_err(|e| format!("Lost track of {name}: {e}"))
}

/// Hands the game to another Android app. Returns once Android accepted the intent; the
/// session ends when Romora comes back to the front.
#[cfg(target_os = "android")]
pub fn start_intent(intent: &spec::Intent) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    use jni::JavaVM;

    let ctx = ndk_context::android_context();
    // SAFETY: tao initialises the Android context with the app's JavaVM and application
    // context before any Tauri command can run, and both live as long as the process.
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let context = unsafe { JObject::from_raw(ctx.context().cast()) };

    let outcome = (|| -> jni::errors::Result<()> {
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
        // FLAG_ACTIVITY_NEW_TASK (needed from the application context) and
        // FLAG_GRANT_READ_URI_PERMISSION for content:// ROMs.
        env.call_method(&i, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x1000_0000 | 0x0000_0001)])?;
        env.call_method(&context, "startActivity", "(Landroid/content/Intent;)V", &[JValue::from(&i)])?;
        Ok(())
    })();

    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
        return Err(format!("Android could not open {}. Is it installed?", intent.package));
    }
    outcome.map_err(|e| format!("Could not start {}: {e}", intent.package))
}
