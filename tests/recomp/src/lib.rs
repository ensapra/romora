//! The setup engine can be tested without a window, Tauri, a ROM, or desktop libraries.
#![allow(dead_code)]
#[path = "../../../src-tauri/src/recomp/mod.rs"]
mod recomp;
#[path = "../../../src-tauri/src/autosetup/ini.rs"]
pub mod ini;
pub mod autosetup { pub use crate::ini; }

/// Minimal launcher command shape for exercising the real desktop process runner without
/// linking Tauri or native windowing libraries.
pub mod spec {
    use std::path::PathBuf;
    #[derive(Debug, Clone)]
    pub struct Command {
        pub program: PathBuf,
        pub args: Vec<String>,
        pub cwd: PathBuf,
        pub env: Vec<(String, String)>,
        pub completion: Option<crate::recomp::Completion>,
    }
}
#[path = "../../../src-tauri/src/launcher/process.rs"]
mod process_runner;
