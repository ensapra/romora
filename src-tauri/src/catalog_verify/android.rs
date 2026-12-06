//! Android builds: the app id inside the APK must be the catalog's `package` (Romora asks
//! Android for that id to tell whether the emulator is installed), and the activity Romora
//! opens must exist in the app. Read with `aapt2` from the Android SDK's build-tools.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::report::Status;
use crate::catalog::AndroidLaunch;

/// `aapt2` from the newest build-tools of the SDK at ANDROID_HOME (or ANDROID_SDK_ROOT).
pub fn aapt2() -> Option<PathBuf> {
    let sdk = std::env::var_os("ANDROID_HOME").or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))?;
    let tools = PathBuf::from(sdk).join("build-tools");
    let mut versions: Vec<String> = std::fs::read_dir(&tools).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    versions.sort_by_key(|v| v.split(|c: char| !c.is_ascii_digit()).map(|n| n.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>());
    let exe = if cfg!(windows) { "aapt2.exe" } else { "aapt2" };
    versions.iter().rev().map(|v| tools.join(v).join(exe)).find(|p| p.is_file())
}

fn dump(aapt2: &Path, args: &[&str], apk: &Path) -> Result<String, String> {
    let out = Command::new(aapt2).arg("dump").args(args).arg(apk).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Every `android:name` value in a manifest as `aapt2 dump xmltree` prints it.
fn names(xmltree: &str) -> Vec<&str> {
    const KEY: &str = "android:name(0x01010003)=\"";
    xmltree.lines().filter_map(|l| l.split_once(KEY).and_then(|(_, rest)| rest.split('"').next())).collect()
}

/// The checks for one downloaded APK: (check, status, detail).
pub fn check(aapt2: &Path, apk: &Path, launch: Option<&AndroidLaunch>) -> Vec<(&'static str, Status, String)> {
    let Some(launch) = launch else {
        return vec![("app id", Status::Fail, "no [builds.android] table right below the android build: Romora can't start the app".into())];
    };
    let real = match dump(aapt2, &["packagename"], apk) {
        Ok(id) => id.trim().to_string(),
        Err(e) => return vec![("app id", Status::Fail, format!("not an APK Android can read: {e}"))],
    };
    let mut rows = vec![if real == launch.package {
        ("app id", Status::Ok, real.clone())
    } else {
        ("app id", Status::Fail, format!("the APK's app id is `{real}`, but [builds.android] package says `{}`", launch.package))
    }];
    if let Some(activity) = &launch.activity {
        // Romora opens `<package>/<activity>`; a leading dot is relative to the package.
        let full = if activity.starts_with('.') { format!("{real}{activity}") } else { activity.clone() };
        rows.push(match dump(aapt2, &["xmltree", "--file", "AndroidManifest.xml"], apk) {
            Ok(tree) if names(&tree).iter().any(|n| *n == full || (n.starts_with('.') && format!("{real}{n}") == full)) => {
                ("activity", Status::Ok, full)
            }
            Ok(_) => ("activity", Status::Fail, format!("the app has no activity `{full}`, so Romora could not open games in it")),
            Err(e) => ("activity", Status::Warn, format!("could not read the manifest: {e}")),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_activity_names_from_aapt2_output() {
        let tree = r#"N: android=http://schemas.android.com/apk/res/android (line=2)
  E: manifest (line=2)
    A: package="org.ppsspp.ppsspp" (Raw: "org.ppsspp.ppsspp")
      E: activity (line=40)
        A: http://schemas.android.com/apk/res/android:name(0x01010003)="org.ppsspp.ppsspp.PpssppActivity" (Raw: "org.ppsspp.ppsspp.PpssppActivity")"#;
        assert_eq!(names(tree), ["org.ppsspp.ppsspp.PpssppActivity"]);
    }
}
