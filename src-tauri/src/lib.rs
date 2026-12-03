mod catalog;
mod options;
mod settings;
#[allow(dead_code)] // wired up once RomM sync lands
mod sync;

use std::collections::HashMap;

/// Every catalog entry bundled with this build.
#[tauri::command]
fn list_catalog() -> Vec<catalog::Manifest> {
    catalog::bundled()
}

/// Ranked ways to play a game on this device.
#[tauri::command]
fn play_options(platform: String, title: String, sha1: Option<String>) -> Vec<options::PlayOption> {
    let game = options::Game { platform, title, sha1 };
    // Scores and settings are not stored yet; defaults until they are.
    options::for_game(
        &game,
        &catalog::bundled(),
        &HashMap::new(),
        &settings::Settings::default(),
        catalog::current_platform(),
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());

    // In-app updates come from GitHub releases; mobile updates go through the stores.
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    builder
        .invoke_handler(tauri::generate_handler![list_catalog, play_options])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
