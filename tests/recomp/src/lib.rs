//! The setup engine can be tested without a window, Tauri, a ROM, or desktop libraries.
#![allow(dead_code)]
#[path = "../../../src-tauri/src/recomp/mod.rs"]
mod recomp;
#[path = "../../../src-tauri/src/autosetup/ini.rs"]
pub mod ini;
pub mod autosetup { pub use crate::ini; }
#[path = "../../../src-tauri/src/text.rs"]
mod text;
#[path = "../../../src-tauri/src/nintendo_disc.rs"]
mod nintendo_disc;

/// Minimal launcher command shape for exercising the real desktop process runner without
/// linking Tauri or native windowing libraries.
pub mod spec {
    use std::path::{Path, PathBuf};
    pub fn ensure_executable(_: &Path) {}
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

#[path = "../../../src-tauri/src/save_files.rs"]
mod save_files;
#[path = "../../../src-tauri/src/launcher/tree_saves.rs"]
mod tree_saves;
