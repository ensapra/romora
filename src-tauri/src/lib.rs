mod apps;
mod catalog;
mod config;
mod github;
mod library;
mod options;
mod romm;
mod saves;
mod settings;
mod storage;
mod sync;

use std::collections::HashMap;

use tauri::Manager;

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

/// Every catalog entry that has a build for this device.
#[tauri::command]
fn store_items() -> Vec<catalog::Manifest> {
    let platform = catalog::current_platform();
    catalog::bundled().into_iter().filter(|m| m.build_for(platform).is_some()).collect()
}

/// Where to download a catalog entry for this device, from its latest GitHub release.
#[tauri::command]
async fn resolve_download(id: String) -> Result<github::Download, String> {
    let manifest = catalog::bundled()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("{id} is not in the catalog"))?;
    github::resolve(&manifest, catalog::current_platform()).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(library::Library::new(app.handle()));
            Ok(())
        });

    // In-app updates come from GitHub releases; mobile updates go through the stores.
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    builder
        .invoke_handler(tauri::generate_handler![
            list_catalog,
            play_options,
            resolve_download,
            store_items,
            library::setup_state,
            library::romm_probe,
            library::romm_login,
            library::set_local_folder,
            library::reset_setup,
            library::list_games,
            library::game_cover,
            library::game_details,
            library::list_saves,
            saves::sync_game_saves,
            saves::sync_all_saves,
            saves::resolve_save_conflict,
            saves::list_save_backups,
            saves::restore_save_backup,
            saves::game_save_dir,
            saves::sync_settings,
            saves::set_conflict_policy,
            library::storage_usage,
            storage::storage_folders,
            storage::set_storage_folder,
            apps::installed_apps,
            apps::install_app,
            apps::uninstall_app,
            library::download_game,
            library::cancel_download,
            library::delete_local,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
