//! Exercise the real provider adapters without Tauri or desktop GUI libraries.
#![allow(dead_code)]
#[path = "../../../src-tauri/src/locks.rs"]
mod locks;
#[path = "../../../src-tauri/src/titles.rs"]
mod titles;
#[path = "../../../src-tauri/src/platforms/mod.rs"]
mod platforms;
#[path = "../../../src-tauri/src/addons/manifest.rs"]
pub mod manifest;
#[path = "../../../src-tauri/src/addons/wallpapers.rs"]
pub mod wallpaper_adapter;
mod http { pub const USER_AGENT: &str = "Romora artwork tests"; }
mod addons {
    // The test credential store contains dummy values only; production uses the system keychain.
    pub fn fields_of(_: &str) -> serde_json::Map<String, serde_json::Value> {
        ["api-key", "client-id", "client-secret", "dev-id", "dev-password", "username", "password"].into_iter()
            .map(|key| (key.to_string(), serde_json::Value::String("test-secret".into()))).collect()
    }
    pub mod script {
        pub fn url_encode(value: &str) -> String {
            value.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
        }
    }
}

use addons::fields_of;
use addons::script;
