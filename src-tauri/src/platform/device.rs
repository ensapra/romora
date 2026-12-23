//! What this Android device can run: its processor type (ABI) and Android version, checked
//! against what an APK needs, so the Store never offers one that won't install.

use std::sync::OnceLock;

/// The ABI this app runs as: Android loads the native code that best fits the device.
fn abi() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64-v8a",
        "arm" => "armeabi-v7a",
        "x86_64" => "x86_64",
        "x86" => "x86",
        other => other,
    }
}

/// ABIs a device of `abi` also runs: 64-bit ARM phones run 32-bit ARM apps, x86_64 runs x86.
fn runs(abi: &str, needed: &str) -> bool {
    abi == needed || matches!((abi, needed), ("arm64-v8a", "armeabi-v7a") | ("x86_64", "x86"))
}

/// The device's Android API level, read once. None when it can't be read (never on a computer).
fn sdk() -> Option<u32> {
    static SDK: OnceLock<Option<u32>> = OnceLock::new();
    *SDK.get_or_init(|| {
        if !cfg!(target_os = "android") {
            return None;
        }
        let out = std::process::Command::new("getprop").arg("ro.build.version.sdk").output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    })
}

/// Whether this is an Android device on API level `needed` or newer (an unreadable version
/// counts: Android itself says no then).
pub fn android_at_least(needed: u32) -> bool {
    cfg!(target_os = "android") && sdk().is_none_or(|have| have >= needed)
}

/// Why an APK needing `abis` and `min_sdk` can't run on this device, or None when it can (or
/// when this isn't Android, or nothing is known).
pub fn android_mismatch(platform: &str, abis: &[String], min_sdk: Option<u32>) -> Option<String> {
    if platform != "android" || !cfg!(target_os = "android") {
        return None;
    }
    check(abi(), sdk(), abis, min_sdk)
}

fn check(abi: &str, sdk: Option<u32>, abis: &[String], min_sdk: Option<u32>) -> Option<String> {
    if !abis.is_empty() && !abis.iter().any(|a| runs(abi, a)) {
        return Some(format!("Its Android app is built for {}, not this device's processor.", abis.join(", ")));
    }
    match (sdk, min_sdk) {
        (Some(have), Some(need)) if have < need => Some(format!("It needs a newer Android (API {need}; this device has {have}).")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apks_for_another_processor_or_newer_android_are_refused() {
        let arm64 = vec!["arm64-v8a".to_string()];
        assert_eq!(check("arm64-v8a", Some(34), &arm64, Some(33)), None);
        assert!(check("x86_64", Some(34), &arm64, None).is_some());
        assert_eq!(check("arm64-v8a", Some(30), &["armeabi-v7a".to_string()], None), None, "64-bit ARM runs 32-bit ARM apps");
        assert!(check("arm64-v8a", Some(28), &[], Some(33)).is_some());
        assert_eq!(check("arm64-v8a", None, &[], Some(33)), None, "unknown version: offered");
    }
}
