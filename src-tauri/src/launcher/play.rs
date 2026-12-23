//! Shared preparation and play-session orchestration.

use super::*;

pub(super) async fn run(
    app: &AppHandle,
    id: &str,
    option: Option<String>,
    pad: Option<String>,
    save_choice: Option<crate::save_formats::SaveChoice>,
    offline: bool,
) -> Result<(), Failure> {
    let lib = app.state::<Library>();
    let mut game = lib.game_file(id).await?;
    let m = choose(app, &game, option).await?;
    let name = Some(m.name.as_str());
    let platform = catalog::current_platform();
    let build = m
        .build_for(platform)
        .cloned()
        .ok_or_else(|| format!("{} has no build for this device", m.name))?;

    emit(app, id, Stage::Preparing, name, None, None);
    // A newer release goes in first; the game starts either way.
    let update_note = crate::app_updates::before_launch(app, &m, id).await;
    let install_path = install::ensure_app(app, &m.id).await?;
    // An Android emulator is its own app, started by intent; Romora's copy of its APK is not it.
    let install_path = if cfg!(target_os = "android") { Default::default() } else { install_path };
    let install_dir = if install_path.is_file() {
        install_path.parent().unwrap_or(Path::new("")).to_path_buf()
    } else {
        install_path.clone()
    };
    // The program's own handoff.json, when it ships one, says how to start it and move its
    // files and saves; it replaces a port's recomplauncher.json setup.
    let handoff = super::handoff::locate(app, &m, &build, &install_dir).await;
    // A port with a recomplauncher profile may extract what it needs itself, or not need the ROM.
    #[cfg(not(target_os = "android"))]
    let native_begin = if m.kind == Kind::Port && handoff.is_none() {
        Some(
            recomp::begin(
                app,
                &install_dir,
                &game,
                &m,
                m.repo_for(&build.platform),
                pad.as_deref(),
                false,
            )
            .await?,
        )
    } else {
        None
    };
    #[cfg(target_os = "android")]
    let _ = pad;
    let needs_original = if let Some(h) = &handoff {
        h.needs_rom()
    } else {
        #[cfg(not(target_os = "android"))]
        {
            native_begin
                .as_ref()
                .is_none_or(|begun| begun.needs_original)
        }
        #[cfg(target_os = "android")]
        {
            true
        }
    };
    #[cfg(not(target_os = "android"))]
    let appimage_root = native_begin
        .as_ref()
        .and_then(|begun| begun.appimage_root.clone());
    if needs_original {
        install::ensure_rom(app, &game).await?;
        game.downloaded = true;
    }
    emit(app, id, Stage::Syncing, name, None, None);
    // Saves the last session left waiting (Android) come back first, from the emulator
    // they were played with, before the choice changes.
    let waiting = match super::quiet_sync::settle(app, id).await {
        Ok(super::quiet_sync::Settled::StillOpen) => Some(format!("{} is still open from last time, so its saves sync once it closes.", m.name)),
        // Anything it left undecided is in the sync below, which stops the launch for it.
        Ok(super::quiet_sync::Settled::Synced(_)) => None,
        Err(e) => Some(format!("Saves from last time were not synced: {e}")),
    };
    app.state::<Launcher>()
        .records
        .update(id, |r| r.choice = Some(m.id.clone()))?;

    // The player chose to play with this device's save while RomM couldn't be reached: no
    // second wait for it. The saves sync after the game, or before the next Play.
    let mut notes = if offline {
        vec!["Playing with this device's save. It syncs with RomM after you play.".to_string()]
    } else {
        session::before_play(saves::sync_game(app, id).await, false)?
    };
    notes.extend(waiting);
    notes.extend(update_note);
    // Handoff: the files it needs, then the latest synced saves, before it starts.
    let handoff_saves = handoff.as_ref().and_then(|h| h.game_saves(&m, &game));
    if let Some(h) = &handoff {
        notes.extend(h.set_up(app, &m, &game).await?);
        if let Some(s) = &handoff_saves {
            std::fs::create_dir_all(&game.save_dir).map_err(|e| format!("Could not create the save folder: {e}"))?;
            h.restore(s).await?;
            if s.starts_from_another_playthrough()? {
                notes.push(format!("{} still has the save of the playthrough you left, and gives Romora no way to clear it. Start a new game in it for this one.", m.name));
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    let native = if let Some(pending) = native_begin.and_then(|begun| begun.pending) {
        pending.saves.restore()?;
        let prepared = recomp::prepare(app, pending, &game, &m, false).await?;
        notes.extend(prepared.notes.clone());
        Some(prepared)
    } else {
        None
    };
    std::fs::create_dir_all(&game.save_dir)
        .map_err(|e| format!("Could not create the save folder: {e}"))?;
    // One save across emulators: another emulator's save with the same layout is copied to
    // the name this one reads.
    let choice = save_choice.unwrap_or(lib.settings().save_conversion);
    notes.extend(crate::save_formats::adopt(&crate::catalog::all(), &m, &game.platform, &game.save_dir, &game.path, choice)?);
    let manifest_setup = {
        #[cfg(not(target_os = "android"))]
        {
            native.is_some()
        }
        #[cfg(target_os = "android")]
        {
            false
        }
    };
    let native_owns_saves = {
        #[cfg(not(target_os = "android"))]
        {
            native.as_ref().is_some_and(|n| n.manages_saves)
        }
        #[cfg(target_os = "android")]
        {
            false
        }
    };
    // Saves that will stay where the program keeps them: say so, never lose them silently.
    let support = if handoff_saves.is_some() {
        save_support::SaveSupport::Synced
    } else if m.kind == Kind::Port {
        save_support::for_port(&m, platform, manifest_setup.then_some(native_owns_saves))
    } else {
        save_support::for_game(&m, platform, &game.platform)
    };
    if lib.saves_on_romm() {
        notes.extend(support.note(&m.name));
    }

    let values = spec::Placeholders {
        rom: game.path.clone(),
        saves: game.save_dir.clone(),
        install: install_dir.clone(),
        rom_uri: None,
        shared: None,
        package: None,
        core: None,
    };
    let window = lib.settings().window_mode;
    // Ports open their own launcher unless the player chose "Skip to game" for this game.
    let record = app.state::<Launcher>().records.get(id);
    let skip_to_game = m.kind != Kind::Port || record.skip_to_game;
    let launcher_note = format!(
        "{} opens its own launcher first (turn on \"Skip to game\" in the game's info to go straight in). If it asks for your game, it is at {}",
        m.name,
        game.path.display()
    );
    let args = spec::args(&build, m.kind, window, &values);
    if !manifest_setup
        && handoff.is_none()
        && m.kind == Kind::Port
        && !args
            .iter()
            .any(|a| a.contains(&*game.path.to_string_lossy()))
        && !build.rom_beside_executable
    {
        notes.push(format!(
            "The first time, {} asks for your ROM. It is at {}",
            m.name,
            game.path.display()
        ));
    }

    #[cfg(target_os = "android")]
    if let Some(h) = &handoff {
        // Saves come back once the game closes or Romora is in front again (quiet_sync),
        // through the game itself. They are marked waiting first: if Android ends Romora
        // during play, its next start syncs them.
        let (_, started_unix) = start_session(app);
        let before = quiet_sync::mark_pending(app, id, started_unix);
        h.launch(app, &game, window).inspect_err(|_| quiet_sync::restore_pending(app, id, before))?;
        watch_game(app, &game, h.package(), false, h.handoff.launch.close_notice, &mut notes);
        emit(app, id, Stage::Running, name, (!notes.is_empty()).then(|| notes.join("\n")), None);
        let _ = (native_owns_saves, args, handoff_saves);
        return Ok(());
    }

    #[cfg(target_os = "android")]
    {
        // The app Android has installed (its id read from Romora's download) is the one started.
        let package = crate::apps::android_package(app, &m.id);
        let android = match (build.android.clone(), package) {
            (Some(launch), Some(package)) => catalog::AndroidLaunch { package, ..launch },
            (Some(launch), None) => launch,
            (None, Some(package)) => catalog::AndroidLaunch {
                package,
                activity: None,
                action: None,
                data: None,
                extras: Default::default(),
                rom_path: false,
                cores: Default::default(),
                config: None,
            },
            (None, None) => return Err(format!("Romora does not know how to start {} on Android yet", m.name).into()),
        };
        let android = &android;
        let mut values = values;
        // Only apps that open the game from a content:// link get one; apps that open it by
        // path (RetroArch) never need Romora's FileProvider.
        if spec::uses_rom_uri(android) {
            values.rom_uri = Some(android::content_uri(&game.path)?);
        }
        values.package = Some(android.package.clone());
        if !android.cores.is_empty() {
            let core = android.cores.get(&game.platform).ok_or_else(|| {
                format!("{} has no core for this console in Romora yet. Pick another way to play.", m.name)
            })?;
            values.core = Some(core.clone());
            if app.state::<Launcher>().records.get(id).sessions == 0 {
                notes.push(format!(
                    "The first time, {} may ask for its \"{core}\" core: get it in its Main Menu > Online Updater > Core Downloader.",
                    m.name
                ));
            }
        }
        // Apps that open games by path, and their settings file, use Romora's shared folder.
        // Saves in shared storage alone don't block Play: without "All files access" they
        // just stay on this device.
        let needs_shared = android.rom_path || android.config.is_some() || m.saves.iter().any(|s| s.path.contains("{shared}"));
        let shared = if !needs_shared && m.saves.iter().any(|s| s.in_shared_storage()) {
            crate::platform::applications::shared_root_for(app, &android.package)
        } else if needs_shared {
            let Some(shared) = crate::platform::applications::shared_root_for(app, &android.package) else {
                let _ = crate::platform::applications::open_android_permission(app.clone(), "all_files".into());
                return Err(format!(
                    "{} needs Romora's shared folder. Allow \"All files access\" for Romora, then press Play again.",
                    m.name
                )
                .into());
            };
            values.shared = Some(shared.clone());
            Some(shared)
        } else {
            None
        };
        if let (true, Some(shared)) = (android.rom_path, &shared) {
            let to = shared.join("games").join(crate::library::sanitize(&game.platform));
            values.rom = self::shared::copy_game(&game.path, &to)?;
        }
        if let Some(config) = &android.config {
            let file = PathBuf::from(values.fill(&config.file));
            let filled: BTreeMap<String, String> = config.values.iter().map(|(k, v)| (k.clone(), values.fill(v))).collect();
            self::shared::write_config(&file, &filled)?;
        }
        // Saves the app keeps in the shared folder go there before the game, and come back on return.
        // Experimental: an app in Romora's app container keeps its own folder where Romora reads it.
        let app_files = crate::platform::container::app_folders(app, &android.package);
        let at = bridge::Where { install: Path::new(""), program_dir: Path::new(""), rom: &game.path, system: &game.platform, shared: shared.as_deref(), provider: None, app_files: app_files.as_ref() };
        let app_saves = bridge::reachable(&m.saves, platform, &at).filter(|l| l.provider.is_some()).cloned();
        if let Some((loc, folder)) = self::app_folders::patched(app, &m.saves, platform, &game.platform, &android.package, &game.id)? {
            let at = bridge::Where { provider: Some(&folder.copy), ..at };
            if let Some(bridge) = bridge::folder(std::slice::from_ref(&loc), platform, &at) {
                let put = bridge::put_through(&game.save_dir, &bridge, &game.path, |put| if put.written > 0 || !put.removed.is_empty() { folder.push(app, &put.removed) } else { Ok(()) })?;
                notes.extend(put.note(&m.name));
            } else {
                crate::left_saves::no_folder_yet(&game.save_dir)?;
            }
        } else if let Some(loc) = app_saves {
            // Saves in the app's own folder, which it shares through Android's file picker:
            // the first time, the player allows Romora to see it.
            match self::app_folders::open(app, &loc, &android.package, true) {
                Ok(Some(folder)) => {
                    let at = bridge::Where { provider: Some(&folder.copy), ..at };
                    if let Some(bridge) = bridge::folder(std::slice::from_ref(&loc), platform, &at) {
                        let put = bridge::put_through(&game.save_dir, &bridge, &game.path, |put| folder.push(app, &put.removed))?;
                        notes.extend(put.note(&m.name));
                    } else {
                        crate::left_saves::no_folder_yet(&game.save_dir)?;
                    }
                }
                Ok(None) => {
                    notes.push(format!("Saves from {} sync once you let Romora see its folder: press Play again and choose \"Use this folder\".", m.name));
                    notes.extend(crate::left_saves::unreachable_note(&game.save_dir, &m.name));
                }
                // After changing playthrough the app would start with the other one's save.
                Err(e) if crate::left_saves::unreachable_note(&game.save_dir, &m.name).is_some() => {
                    return Err(format!("This playthrough's save could not be put in {}: {e}. Press Play again.", m.name).into());
                }
                Err(e) => notes.push(format!("Saves from {} could not be reached: {e}", m.name)),
            }
        } else if let Some(bridge) = bridge::folder(&m.saves, platform, &at) {
            notes.extend(bridge::put_in_place(&game.save_dir, &bridge, &game.path)?.note(&m.name));
        } else if let Some(pick) = bridge::unpicked(&m.saves, platform, &at) {
            // Its save folder is one the player picks in the app; until then saves stay there.
            crate::left_saves::no_folder_yet(&game.save_dir)?;
            notes.push(format!(
                "Saves from {} sync once you choose \"{}\" as its folder when it asks (or in its settings).",
                m.name,
                bridge::pick_label(&pick, shared.as_deref())
            ));
        } else if bridge::reachable(&m.saves, platform, &at).is_some_and(|l| shared.is_some() || !l.in_shared_storage()) {
            crate::left_saves::no_folder_yet(&game.save_dir)?;
        } else {
            // Its saves are out of Romora's reach on this device.
            notes.extend(crate::left_saves::unreachable_note(&game.save_dir, &m.name));
        }
        // Mark the accepted launch before handing off: the return can happen in a few
        // seconds, and the window focus event may arrive while this command unwinds. Its
        // saves are marked waiting too: if Android ends Romora during play, its next start
        // syncs them.
        let (_, started_unix) = start_session(app);
        let before = quiet_sync::mark_pending(app, id, started_unix);
        // Experimental: an app in Romora's app container starts there.
        let launch_plain = (!skip_to_game).then(|| spec::intent_without_game(android)).flatten();
        if launch_plain.is_some() && record.sessions == 0 {
            notes.push(launcher_note.clone());
        }
        let intent = spec::intent(launch_plain.as_ref().unwrap_or(android), &values);
        let contained = crate::platform::container::has(app, &android.package);
        let started = if contained { crate::platform::container::start(app, &intent) } else { self::android::start_intent(&intent) };
        started.inspect_err(|_| quiet_sync::restore_pending(app, id, before))?;
        watch_game(app, &game, &android.package, contained, false, &mut notes);
        emit(
            app,
            id,
            Stage::Running,
            name,
            (!notes.is_empty()).then(|| notes.join("\n")),
            None,
        );
        // Returning to Romora is the only observable completion signal on Android. The
        // external game may still be alive, so report that limitation in the final status.
        let _ = (native_owns_saves, args);
        Ok(())
    }

    #[cfg(not(target_os = "android"))]
    {
        let handoff_command = handoff.as_ref().map(|h| h.command(&game, window)).transpose()?;
        let native_command = handoff_command.clone().or_else(|| native.as_ref().and_then(|native| native.command.clone()));
        let image_fallback = appimage_root
            .as_ref()
            .map(|root| recomp::appimage_fallback(root))
            .transpose()?
            .flatten();
        let program = if let Some(command) = &native_command {
            command.program.clone()
        } else if let Some((program, _)) = &image_fallback {
            program.clone()
        } else {
            spec::resolve_program(&install_path, &build, &m.id, &m.name)?
        };
        if native_command.is_none() && handoff.is_none() && build.rom_beside_executable {
            let beside = program
                .parent()
                .unwrap_or(&install_dir)
                .join(game.path.file_name().unwrap_or_default());
            if !beside.exists() {
                std::fs::copy(&game.path, &beside)
                    .map_err(|e| format!("Could not put the ROM next to {}: {e}", m.name))?;
            }
        }
        let (env, args) = if handoff_command.is_some() {
            // Without Handoff saves, the Addon's emulator setup still points its saves at Romora's folder.
            if handoff_saves.is_none() && m.kind == Kind::Emulator {
                (set_up(app, &m, &game, &program, &install_dir, &[]).await?.0, args)
            } else {
                (Default::default(), args)
            }
        } else if let Some(native) = &native {
            (
                if native.command.is_none() {
                    native.fallback_env.clone()
                } else {
                    Default::default()
                },
                args,
            )
        } else if let Some((_, env)) = image_fallback {
            (env, args)
        } else {
            set_up(
                app,
                &m,
                &game,
                &program,
                &install_dir,
                &spec::arg_templates(&build, m.kind, window),
            )
            .await?
        };
        let cwd = program.parent().unwrap_or(&install_dir).to_path_buf();
        let emulator_saves = if native_owns_saves || handoff_saves.is_some() {
            None
        } else {
            bridge::folder(
                &m.saves,
                platform,
                &bridge::Where { install: &install_dir, program_dir: &cwd, rom: &game.path, system: &game.platform, shared: None, provider: None, app_files: None },
            )
        };
        if let Some(bridge) = &emulator_saves {
            notes.extend(bridge::put_in_place(&game.save_dir, bridge, &game.path)?.note(&m.name));
        } else {
            crate::left_saves::no_folder_yet(&game.save_dir)?;
        }
        let mut cmd = match native_command {
            Some(mut cmd) => {
                if handoff_command.is_some() {
                    cmd.env.extend(env);
                }
                cmd
            }
            None => spec::Command { program, args, cwd, env, completion: None },
        };
        if !skip_to_game {
            if let Some(plain) = spec::without_game(&cmd.args, &game.path) {
                cmd.args = plain;
                if record.sessions == 0 {
                    notes.push(launcher_note.clone());
                }
            }
        }
        // BIOS downloads and configuration are preparation, not time spent playing.
        let (started, started_unix) = start_session(app);
        emit(
            app,
            id,
            Stage::Running,
            name,
            (!notes.is_empty()).then(|| notes.join("\n")),
            None,
        );
        let native_saves = native.as_ref().map(|n| n.saves.clone());
        let status = tauri::async_runtime::spawn_blocking(move || {
            process::run_and_wait(&cmd, move || {
                if let Some(saves) = native_saves {
                    saves.allow_capture()?;
                }
                Ok(())
            })
        })
        .await
        .map_err(|e| e.to_string())?;
        let status = match status {
            Ok(status) => status,
            Err(error) => {
                if let Some(native) = &native {
                    native.saves.collect().map_err(|e| {
                        format!("Could not preserve the port's saves after it failed to start: {e}")
                    })?;
                }
                return Err(error.into());
            }
        };
        let seconds = started.elapsed().as_secs();
        let mapped = native.as_ref().and_then(|n| {
            status
                .code()
                .and_then(|code| n.exit_codes.get(&code.to_string()))
        });
        let failure = if let Some(message) = mapped {
            (message != "ok").then(|| message.clone())
        } else {
            (!status.success() && seconds < records::Record::MIN_SESSION_SECS)
                .then(|| format!("{} closed straight away ({status}). Try another way to play from the game's info.", m.name))
        };
        if let Some(native) = &native {
            if let Err(e) = native.saves.collect() {
                app.state::<Launcher>().running().take();
                return Err(format!("The port's saves were not collected or synced: {e}").into());
            }
        }
        let failure = match (&handoff, &handoff_saves) {
            (Some(h), Some(s)) => match h.collect(s).await {
                // Another copy is still running (it started a second process): the next
                // session's export picks these saves up.
                Ok(crate::handoff::saves::Collected::Busy) => {
                    log::info!("game {id}: {} still busy after it exited; saves collected next time", m.name);
                    failure
                }
                Ok(_) => failure,
                Err(e) => Some(failure.map_or_else(|| format!("Saves were not collected: {e}"), |f| format!("{f}\nSaves were not collected: {e}"))),
            },
            _ => failure,
        };
        // Even a short failed session may have written a save: collect it before reporting
        // the failure, without counting the attempt as play time.
        finish(
            app,
            &game,
            &m,
            emulator_saves.as_ref(),
            seconds,
            started_unix + seconds as i64,
            failure,
            SessionCompletion::ProcessExited,
        )
        .await;
        Ok(())
    }
}

/// Android: watches the game Android just opened, so its saves sync once it closes (see
/// `game_watch`). Only when they sync with RomM. The first time, says how Romora can see the
/// game close while it is in the background.
#[cfg(target_os = "android")]
fn watch_game(app: &AppHandle, game: &GameFile, package: &str, contained: bool, close_notice: bool, notes: &mut Vec<String>) {
    if !app.state::<Library>().saves_on_romm() {
        return;
    }
    super::game_watch::start(app, super::game_watch::Watch {
        game_id: game.id.clone(),
        title: game.title.clone(),
        package: package.to_string(),
        contained,
        close_notice,
    });
    let first = app.state::<Launcher>().records.get(&game.id).sessions == 0;
    if first && !contained && !close_notice && !super::game_watch::usage_access() {
        notes.push("To sync saves as soon as you close a game, allow Romora \"Usage access\" in Android's settings (Apps › Special app access).".into());
    }
}
