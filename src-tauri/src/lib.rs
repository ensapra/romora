mod achievements;
mod addons;
mod apk_update;
mod desktop_update;
mod system_insets;
mod app_updates;
mod apps;
mod archive;
mod autosetup;
mod android_storage;
mod catalog;
mod config;
mod config_sync;
mod downloads;
mod gist;
mod github;
mod handoff;
mod http;
mod launcher;
mod left_saves;
mod library;
mod locks;
mod imports;
#[cfg(desktop)]
mod migrate;
mod logging;
mod options;
mod titles;
#[cfg(not(target_os = "android"))]
mod recomp;
mod platforms;
mod nintendo_disc;
mod port_art;
mod readme_pictures;
mod platform;
mod play_window;
mod report;
mod romm;
mod romm_channels;
mod playthroughs;
#[cfg(test)]
mod romm_live;
mod saves;
mod save_formats;
mod save_files;
mod save_support;
mod favourites;
mod secrets;
mod settings;
mod shortcuts;
mod sources;
mod storage;
mod sync;
mod web_pictures;
mod wildcard;

use tauri::Manager;

/// Every entry the enabled Addons list, merged by project.
#[tauri::command]
fn list_catalog() -> Vec<catalog::Manifest> {
    catalog::all().as_ref().clone()
}

/// Display names of every console Romora knows, by RomM slug ("philips-cd-i" -> "Philips CD-i").
#[tauri::command]
fn console_names() -> std::collections::HashMap<&'static str, &'static str> {
    platforms::all_names().iter().copied().collect()
}

/// Operating system identity and the native features available to the UI.
#[tauri::command]
fn platform_info() -> platform::PlatformInfo {
    platform::current()
}

/// Every entry with a build for this device, as the Store shows it: the entry, what Romora
/// can do with it here (`support`), its app icon as `art` and a wide picture as `banner`
/// (all its source's pictures stay in `pictures`). Entries Romora can't install here are
/// listed too when a source has a build, marked so: the Store never hides what it can't do.
/// `icons` are more places to look for an app icon, tried in turn (from the icons Addons).
#[tauri::command]
fn store_items() -> Vec<serde_json::Value> {
    let platform = catalog::current_platform();
    catalog::all()
        .iter()
        .filter(|m| m.build_for(platform).is_some())
        .filter_map(|m| {
            let mut v = serde_json::to_value(m).ok()?;
            let o = v.as_object_mut()?;
            o.insert("pictures".into(), serde_json::to_value(&m.art).ok()?);
            o.insert("art".into(), m.art.icon.clone().into());
            let icons = addons::pictures::icon_urls(m);
            if !icons.is_empty() {
                o.insert("icons".into(), icons.into());
            }
            o.insert("banner".into(), m.art.hero.clone().or_else(|| m.art.cover.clone()).into());
            o.insert("support".into(), serde_json::to_value(m.support(platform)).ok()?);
            Some(v)
        })
        .collect()
}

/// Where to download an entry for this device: the newest release in `channel` (stable
/// unless asked), or `version`.
#[tauri::command]
async fn resolve_download(id: String, channel: Option<addons::releases::Channel>, version: Option<String>) -> Result<addons::releases::Download, String> {
    let manifest = catalog::find(&id).ok_or_else(|| format!("{id} is no longer listed by any Addon"))?;
    addons::releases::resolve(&manifest, catalog::current_platform(), channel, version.as_deref()).await
}

/// Every release of an entry this device can install, newest first, for picking a version.
#[tauri::command]
async fn list_releases(id: String) -> Result<Vec<addons::releases::Release>, String> {
    let manifest = catalog::find(&id).ok_or_else(|| format!("{id} is no longer listed by any Addon"))?;
    addons::releases::list(&manifest).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    // Folders from an earlier app id move over before anything opens them.
    #[cfg(desktop)]
    migrate::old_folders(&context.config().identifier);

    let builder = tauri::Builder::default();
    // A shortcut started while Romora runs hands its game to the open window (shortcuts.rs).
    // Registered first, as the plugin asks, so a second copy quits before doing anything.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        // A game shortcut gets the small play window; opening Romora again shows Romora.
        match shortcuts::LaunchRequests::offer(app, args.iter().skip(1).map(String::as_str)) {
            Some(id) => play_window::for_shortcut(app, id),
            None => play_window::show_main_window(app.clone()),
        }
    }));
    // Web pictures come through Romora's cache folder (web_pictures.rs).
    let builder = web_pictures::register(builder)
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
            app.manage(shortcuts::LaunchRequests::default());
            app.manage(play_window::PlayWindow::default());
            // The main window starts hidden; a game shortcut shows only the small play window.
            #[cfg(desktop)]
            let shortcut_game = {
                let args: Vec<String> = std::env::args().skip(1).collect();
                shortcuts::LaunchRequests::offer(app.handle(), args.iter().map(String::as_str))
            };
            #[cfg(mobile)]
            let shortcut_game = None;
            play_window::start(app.handle(), shortcut_game);
            // Before anything installs an app or reads the catalog.
            platform::patched::remember(app.handle());
            app.manage(downloads::Downloads::new(app.handle()));
            // Anything left unfinished last time carries on where it stopped.
            app.state::<downloads::Downloads>().pump();
            // Each Addon's last good catalog straight away, then due refreshes in the background.
            app.manage(addons::Addons::new(app.handle()));
            addons::Addons::start(app.handle());
            app_updates::start(app.handle());
            downloads::throttle::set_limit_mbps(app.state::<library::Library>().settings().max_speed_mbps);
            app.manage(favourites::Favourites::new(app.handle(), secrets));
            app.manage(launcher::Launcher::new(app.handle()));
            // Copies out saves the old app container left behind, before those games sync.
            launcher::container_rescue::start(app.handle());
            // Syncs right away the saves a game left waiting: Android may have closed Romora during play.
            launcher::sync_waiting_saves(app.handle());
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
        .plugin(platform::applications::plugin())
        .plugin(handoff::android::plugin())
        .plugin(shortcuts::android::plugin())
        .plugin(platform::folders::plugin());

    // In-app updates come from GitHub releases; mobile updates go through the stores.
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    builder
        .invoke_handler(tauri::generate_handler![
            shortcuts::create_shortcuts,
            shortcuts::create_desktop_shortcuts,
            shortcuts::take_launch_request,
            play_window::show_main_window,
            play_window::play_window_state,
            play_window::play_window_done,
            console_names,
            addons::addons_list,
            addons::addon_set_enabled,
            addons::addon_covers,
            addons::addon_wallpapers,
            addons::addon_order,
            addons::addon_order_move,
            addons::addon_set_field,
            addons::addon_check,
            library::romm_connect,
            library::romm_check,
            library::romm_disconnect,
            downloads::download_settings,
            downloads::set_download_settings,
            addons::addons_refresh,
            addons::addon_preview,
            addons::addon_install,
            addons::addon_removal_impact,
            addons::addon_remove,
            addons::addon_directory,
            addons::set_source_choice,
            list_catalog,
            list_releases,
            app_updates::app_updates,
            apps::app_versions,
            apps::app_support,
            apps::install_app_version,
            apps::use_app_version,
            apps::remove_app_version,
            platform_info,
            favourites::play_options,
            resolve_download,
            store_items,
            apk_update::check_apk_update,
            apk_update::download_apk_update,
            apk_update::install_apk_update,
            desktop_update::check_app_update,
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
            library::game_picture,
            library::window_mode,
            system_insets::system_insets,
            library::set_window_mode,
            library::prereleases,
            library::set_prereleases,
            library::list_saves,
            saves::romm_game_id,
            saves::sync_game_saves,
            save_formats::save_compat,
            saves::resolve_save_conflict,
            saves::list_save_backups,
            saves::restore_save_backup,
            saves::import_save,
            saves::use_save,
            saves::game_save_dir,
            saves::sync_settings,
            saves::set_backups_per_save,
            saves::clear_save_backups,
            saves::set_save_conversion,
            launcher::save_conversion,
            launcher::save_programs,
            launcher::check_saves,
            launcher::refresh_saves,
            playthroughs::playthroughs,
            playthroughs::use_playthrough,
            playthroughs::new_playthrough,
            library::storage_usage,
            storage::storage_folders,
            storage::set_storage_folder,
            apps::installed_apps,
            apps::downloaded_app_icons,
            downloads::install_app,
            apps::uninstall_app,
            apps::link_app,
            platform::applications::android_permissions,
            platform::patched::app_patching,
            platform::patched::set_app_patching,
            platform::patched::needs_reinstall,
            platform::patched::uninstall_for_reinstall,
            launcher::container_rescue::old_container,
            launcher::container_rescue::clear_old_container,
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
            library::remove_game,
            library::allow_delete_local,
            library::set_allow_delete_local,
            favourites::github_account,
            favourites::github_sign_in_start,
            favourites::github_sign_in_poll,
            favourites::github_sign_out,
            favourites::set_favourite,
            favourites::favourite_choices,
            favourites::merge_favourite_choices,
            launcher::play_game,
            launcher::prepare_game,
            launcher::setup_game,
            launcher::game_choice,
            launcher::set_game_choice,
            launcher::game_skip_to_game,
            launcher::set_game_skip_to_game,
            launcher::game_setups,
            port_art::port_art,
            readme_pictures::app_pictures,
            launcher::running_game,
            launcher::open_bios_folder,
            launcher::open_game_folder,
            library::romm_sign_in_again,
            library::romm_account,
            launcher::native_setup,
            launcher::native_setup_available,
            gist::settings_sync_pull,
            gist::settings_sync_push,
            config_sync::config_sync_read,
            config_sync::config_sync_write,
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
