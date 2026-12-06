mod achievements;
mod apk_update;
mod system_insets;
mod apps;
mod archive;
mod autosetup;
mod android_storage;
mod catalog;
mod config;
mod downloads;
mod gist;
mod github;
mod http;
mod launcher;
mod library;
mod imports;
#[cfg(desktop)]
mod migrate;
mod logging;
mod options;
#[cfg(not(target_os = "android"))]
mod recomp;
mod platforms;
mod published;
mod port_art;
mod platform;
mod report;
mod romm;
#[cfg(test)]
mod romm_live;
mod saves;
mod save_support;
mod scores;
mod secrets;
mod settings;
mod sources;
mod storage;
mod sync;
mod virustotal;

use tauri::Manager;

/// Every catalog entry: the latest downloaded catalog, else the one bundled with this build.
#[tauri::command]
fn list_catalog() -> Vec<catalog::Manifest> {
    catalog::all()
}

/// Operating system identity and the native features available to the UI.
#[tauri::command]
fn platform_info() -> platform::PlatformInfo {
    platform::current()
}

/// A catalog entry as the Store shows it: the entry, and how many players liked it.
#[derive(serde::Serialize)]
struct StoreItem {
    #[serde(flatten)]
    manifest: catalog::Manifest,
    /// Thumbs up over every game, from the community scores; ranks "Trending" and "Popular".
    popularity: u32,
}

/// Every catalog entry that has a build for this device.
#[tauri::command]
async fn store_items(scores: tauri::State<'_, scores::Scores>) -> Result<Vec<StoreItem>, String> {
    let platform = catalog::current_platform();
    let tallies = scores.current().await.entries;
    Ok(catalog::all()
        .into_iter()
        .filter(|m| m.build_for(platform).is_some())
        .map(|m| StoreItem { popularity: tallies.get(&m.id).map_or(0, |t| t.up), manifest: m })
        .collect())
}

/// What installing a catalog entry would download, and VirusTotal's result for that file.
#[derive(serde::Serialize)]
struct Resolved {
    #[serde(flatten)]
    download: github::Download,
    scan: virustotal::Scan,
    /// The file's SHA-256, passed back to `install_app` to install a flagged file anyway.
    sha256: Option<String>,
}

/// Where to download a catalog entry for this device, from its latest GitHub release.
#[tauri::command]
async fn resolve_download(app: tauri::AppHandle, id: String) -> Result<Resolved, String> {
    let manifest = catalog::all()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("{id} is not in the catalog"))?;
    let download = github::resolve(&manifest, catalog::current_platform()).await?;
    let check = app.state::<virustotal::VirusTotal>().check(&download).await;
    Ok(Resolved { download, scan: check.scan, sha256: check.sha256 })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    // Folders from an earlier app id move over before anything opens them.
    #[cfg(desktop)]
    migrate::old_folders(&context.config().identifier);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Ok(dir) = app.path().app_log_dir() {
                logging::init(dir);
            }
            log::info!(
                "Romora {} started on {} ({})",
                app.package_info().version,
                os_info::get(),
                std::env::consts::ARCH
            );
            let config_dir = app.path().app_config_dir()?;
            let secrets = secrets::open(&config_dir);
            app.manage(library::Library::new(app.handle(), secrets.clone()));
            // Before the download queue starts: installs check VirusTotal results.
            app.manage(virustotal::VirusTotal::new(app.handle()));
            app.manage(downloads::Downloads::new(app.handle()));
            // Anything left unfinished last time carries on where it stopped.
            app.state::<downloads::Downloads>().pump();
            // The last downloaded catalog, then a look for a newer one in the background.
            app.manage(catalog::live::LiveCatalog::new(app.handle()));
            catalog::live::LiveCatalog::start(app.handle());
            app.manage(scores::Scores::new(app.handle(), secrets));
            app.manage(launcher::Launcher::new(app.handle()));
            app.manage(gist::GistSync::new(app.handle()));
            app.manage(achievements::Achievements::new(app.handle()));
            #[cfg(target_os = "android")]
            apk_update::clean_installed(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(focused) = event {
                launcher::on_focus_changed(window.app_handle(), *focused);
            }
        });

    #[cfg(target_os = "android")]
    let builder = builder
        .plugin(android_storage::plugin())
        .plugin(apk_update::plugin())
        .plugin(system_insets::plugin())
        .plugin(platform::applications::plugin());

    // In-app updates come from GitHub releases; mobile updates go through the stores.
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    builder
        .invoke_handler(tauri::generate_handler![
            catalog::live::catalog_status,
            catalog::live::update_catalog,
            catalog::live::set_catalog_auto,
            list_catalog,
            platform_info,
            scores::play_options,
            resolve_download,
            store_items,
            apk_update::download_apk_update,
            apk_update::install_apk_update,
            android_storage::android_pick_tree,
            android_storage::android_pick_files,
            android_storage::android_pick_image,
            library::setup_state,
            library::list_source_types,
            library::list_sources,
            library::add_source,
            library::add_folder_source,
            library::add_romm_source,
            library::remove_source,
            library::romm_probe,
            library::romm_login,
            library::romm_login_saves,
            library::set_save_target,
            library::set_local_folder,
            library::reset_setup,
            library::list_games,
            library::game_cover,
            library::artwork_options,
            library::choose_artwork,
            library::set_custom_artwork,
            library::clear_custom_artwork,
            library::refresh_artwork,
            library::clear_artwork_cache,
            library::game_details,
            library::cached_game_details,
            library::folder_artwork,
            library::set_folder_artwork,
            library::window_mode,
            system_insets::system_insets,
            library::set_window_mode,
            library::artwork_settings,
            library::set_artwork_settings,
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
            downloads::install_app,
            apps::uninstall_app,
            platform::applications::android_permissions,
            platform::applications::open_android_permission,
            downloads::download_game,
            downloads::list_downloads,
            downloads::pause_download,
            downloads::resume_download,
            downloads::pause_all_downloads,
            downloads::resume_all_downloads,
            downloads::cancel_download,
            downloads::clear_finished_downloads,
            imports::import_roms,
            imports::cancel_import,
            library::delete_local,
            scores::github_account,
            scores::github_sign_in_start,
            scores::github_sign_in_poll,
            scores::github_sign_out,
            scores::set_favourite,
            scores::favourite_choices,
            scores::merge_favourite_choices,
            scores::upload_votes,
            scores::vote,
            launcher::play_game,
            launcher::prepare_game,
            launcher::setup_game,
            launcher::game_choice,
            launcher::set_game_choice,
            launcher::game_setups,
            port_art::port_art,
            launcher::running_game,
            launcher::open_bios_folder,
            launcher::open_game_folder,
            library::bios_setup,
            library::set_bios_source,
            library::romm_sign_in_again,
            library::romm_account,
            launcher::native_setup,
            launcher::native_setup_available,
            gist::settings_sync_pull,
            gist::settings_sync_push,
            achievements::ra_account,
            achievements::ra_sign_in,
            achievements::ra_sign_out,
            achievements::ra_game_progress,
            logging::log_from_ui,
            report::bug_report_preview,
            report::bug_report_send,
            report::bug_report_fallback,
            report::open_bug_report_folder,
        ])
        .run(context)
        .expect("error while running tauri application");
}
