use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HostOs {
    Windows,
    Linux,
    Macos,
    Android,
    Ios,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppUpdates {
    InApp,
    /// Romora downloads its own APK and opens Android's installer (see apk_update.rs).
    Apk,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionCompletion {
    ProcessExit,
    ReturnToApp,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Capabilities {
    pub window_controls: bool,
    pub app_updates: AppUpdates,
    pub storage_folder_selection: bool,
    pub library_folder_selection: bool,
    pub managed_app_installation: bool,
    pub session_completion: SessionCompletion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlatformInfo {
    pub os: HostOs,
    pub arch: String,
    pub catalog_id: &'static str,
    pub capabilities: Capabilities,
}

/// Pure identity and capability construction, also used by tests for non-host platforms.
pub fn from_os_arch(os: &str, arch: &str) -> PlatformInfo {
    let os = match os {
        "windows" => HostOs::Windows,
        "linux" => HostOs::Linux,
        "macos" => HostOs::Macos,
        "android" => HostOs::Android,
        "ios" => HostOs::Ios,
        _ => HostOs::Unknown,
    };
    let catalog_id = match (os, arch) {
        (HostOs::Windows, "x86_64") => "windows-x86_64",
        (HostOs::Linux, "x86_64") => "linux-x86_64",
        (HostOs::Linux, "aarch64") => "linux-aarch64",
        (HostOs::Macos, "aarch64") => "macos-aarch64",
        (HostOs::Macos, "x86_64") => "macos-x86_64",
        (HostOs::Android, _) => "android",
        _ => "unsupported",
    };
    let desktop_arch_supported = matches!(
        (os, arch),
        (HostOs::Windows, "x86_64")
            | (HostOs::Linux, "x86_64" | "aarch64")
            | (HostOs::Macos, "aarch64" | "x86_64")
    );
    let capabilities = match os {
        HostOs::Windows | HostOs::Linux | HostOs::Macos if desktop_arch_supported => Capabilities {
            window_controls: true,
            app_updates: AppUpdates::InApp,
            storage_folder_selection: true,
            library_folder_selection: true,
            managed_app_installation: true,
            session_completion: SessionCompletion::ProcessExit,
        },
        HostOs::Android => Capabilities {
            window_controls: false,
            app_updates: AppUpdates::Apk,
            // Games and saves only (Place::listable); the picked folder is used by path.
            storage_folder_selection: true,
            library_folder_selection: true,
            managed_app_installation: true,
            session_completion: SessionCompletion::ReturnToApp,
        },
        HostOs::Windows | HostOs::Linux | HostOs::Macos | HostOs::Ios | HostOs::Unknown => Capabilities {
            window_controls: false,
            app_updates: AppUpdates::Unavailable,
            storage_folder_selection: false,
            library_folder_selection: false,
            managed_app_installation: false,
            session_completion: SessionCompletion::Unavailable,
        },
    };
    PlatformInfo { os, arch: arch.to_owned(), catalog_id, capabilities }
}

/// Identity of this binary, resolved at the platform boundary.
pub fn current() -> PlatformInfo {
    from_os_arch(std::env::consts::OS, std::env::consts::ARCH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_uses_external_updates_and_returns_to_app() {
        let info = from_os_arch("android", "aarch64");
        assert_eq!(info.os, HostOs::Android);
        assert_eq!(info.catalog_id, "android");
        assert_eq!(info.capabilities.app_updates, AppUpdates::Apk);
        assert_eq!(info.capabilities.session_completion, SessionCompletion::ReturnToApp);
        // Emulator APKs go through the download queue, then Android's install screen.
        assert!(info.capabilities.managed_app_installation);
        assert!(info.capabilities.storage_folder_selection);
        assert!(info.capabilities.library_folder_selection);
    }

    #[test]
    fn mac_architectures_keep_catalog_ids_and_desktop_capabilities() {
        for (arch, id) in [("aarch64", "macos-aarch64"), ("x86_64", "macos-x86_64")] {
            let info = from_os_arch("macos", arch);
            assert_eq!(info.catalog_id, id);
            assert!(info.capabilities.window_controls);
            assert_eq!(info.capabilities.session_completion, SessionCompletion::ProcessExit);
        }
    }

    #[test]
    fn unknown_os_fails_closed() {
        let info = from_os_arch("freebsd", "x86_64");
        assert_eq!(info.os, HostOs::Unknown);
        assert_eq!(info.catalog_id, "unsupported");
        assert_eq!(info.capabilities.app_updates, AppUpdates::Unavailable);
        assert_eq!(info.capabilities.session_completion, SessionCompletion::Unavailable);
        assert!(!info.capabilities.window_controls);
        assert!(!info.capabilities.storage_folder_selection);
        assert!(!info.capabilities.library_folder_selection);
        assert!(!info.capabilities.managed_app_installation);
    }

    #[test]
    fn ios_is_identified_but_has_no_unimplemented_capabilities() {
        let info = from_os_arch("ios", "aarch64");
        assert_eq!(info.os, HostOs::Ios);
        assert_eq!(info.catalog_id, "unsupported");
        assert_eq!(info.capabilities.app_updates, AppUpdates::Unavailable);
        assert_eq!(info.capabilities.session_completion, SessionCompletion::Unavailable);
        assert!(!info.capabilities.library_folder_selection);
    }

    #[test]
    fn unsupported_architecture_does_not_claim_desktop_support() {
        let info = from_os_arch("linux", "riscv64");
        assert_eq!(info.os, HostOs::Linux);
        assert_eq!(info.catalog_id, "unsupported");
        assert_eq!(info.capabilities.app_updates, AppUpdates::Unavailable);
        assert!(!info.capabilities.window_controls);
        assert!(!info.capabilities.managed_app_installation);
    }
}
