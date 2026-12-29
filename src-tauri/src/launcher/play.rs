//! Shared preparation and play-session orchestration.

use super::*;
#[cfg(target_os = "android")]
use super::save_folder::{locate, Located};
use crate::handoff::saves::Restored;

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
    let mut unseen = false;
    let waiting = match super::quiet_sync::settle(app, id).await {
        Ok(super::quiet_sync::Settled::StillOpen) => Some(format!("{} is still open from last time, so its saves sync once it closes.", m.name)),
        // Anything it left undecided is in the sync below, which stops the launch for it.
        Ok(super::quiet_sync::Settled::Synced(_)) => None,
        // Where the saves go below says what to do about it.
        Ok(super::quiet_sync::Settled::OutOfReach(_)) => {
            unseen = true;
            None
        }
        Err(e) => Some(format!("Saves from last time were not synced: {e}")),
    };
    #[cfg(not(target_os = "android"))]
    let _ = unseen;
    // Another game's saves still in the same app come back before this one writes beside them.
    let neighbours = super::quiet_sync::make_way(app, &m, id).await?;
    app.state::<Launcher>()
        .records
        .update(id, |r| r.choice = Some(m.id.clone()))?;

    // The player chose to play with this device's save while RomM couldn't be reached: no
    // second wait for it. The saves sync after the game, or before the next Play.
    let mut notes = if offline {
        vec!["Playing with this device's save. It syncs with RomM after you play.".to_string()]
    } else {
        session::before_play(saves::sync_game(&app.state::<Library>(), id).await, false)?
    };
    notes.extend(waiting);
    notes.extend(neighbours);
    notes.extend(update_note);
    // Handoff: the files it needs, then the latest synced saves, before it starts.
    let handoff_saves = handoff.as_ref().and_then(|h| h.game_saves(&m, &game));
    if let Some(h) = &handoff {
        notes.extend(h.set_up(app, &m, &game).await?);
        if let Some(s) = &handoff_saves {
            std::fs::create_dir_all(&game.save_dir).map_err(|e| format!("Could not create the save folder: {e}"))?;
            let restored = {
                let held = saves::SYNC_LOCK.lock().await;
                h.restore(app, &held, &game, s).await?
            };
            match restored {
                // Two saves without a common past now: the sync finds that and stops the launch for it.
                Restored::Asks => notes.extend(session::before_play(saves::sync_game(&app.state::<Library>(), id).await, offline)?),
                Restored::ImportedOverUnseen => notes.push(unplaced::kept_aside(&game.title)),
                Restored::NotNeeded | Restored::Imported => {}
            }
            if s.starts_from_another_playthrough()? {
                notes.push(format!("{} still has the save of the playthrough you left, and gives Romora no way to clear it. Start a new game in it for this one.", m.name));
            }
        }
    }
    if handoff_saves.is_none() {
        notes.extend(unused_saves::bring_in(app, &game, &m).await?);
    }
    #[cfg(not(target_os = "android"))]
    let native = if let Some(pending) = native_begin.and_then(|begun| begun.pending) {
        notes.extend(pending.saves.restore()?.iter().map(|file| unused_saves::no_use(file, &m.name)));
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
    if handoff_saves.is_none() {
        notes.extend(unused_saves::seen(app, &game, &m).await?);
    }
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
        && !build.android.as_ref().is_some_and(|a| a.rom_pick)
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
        watch_game(app, &game, h.package(), h.handoff.launch.close_notice, &mut notes);
        notes.extend(app.state::<Launcher>().news(id));
        emit(app, id, Stage::Running, name, (!notes.is_empty()).then(|| notes.join("\n")), None);
        let _ = (native_owns_saves, args, handoff_saves);
        return Ok(());
    }

    #[cfg(target_os = "android")]
    {
        // The app Android has installed (its id read from Romora's download) is the one started.
        let package = crate::apps::android_package(&app.state::<Library>(), &m.id);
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
                rom_pick: false,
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
        let pick_dir = self::shared::games(&game.platform);
        let must_copy = android.rom_pick && record.sessions == 0 && !self::shared::picker_reaches(&game.path);
        let needs_shared = must_copy || android.rom_path || android.config.is_some() || m.saves.iter().any(|s| s.path.contains("{shared}"));
        let shared = if needs_shared {
            let Some(shared) = crate::platform::applications::shared_root() else {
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
            values.rom = self::shared::copy_game(&game.path, &shared.join(&pick_dir))?;
        }
        if must_copy {
            if let Some(shared) = &shared {
                self::shared::copy_game(&game.path, &shared.join(&pick_dir))?;
                let file = game.path.file_name().unwrap_or_default().to_string_lossy();
                notes.push(format!(
                    "The first time, {} asks for your game. Pick {file} in Romora/{} on this device's storage. You can delete that copy once the game runs.",
                    m.name,
                    pick_dir.display()
                ));
            }
        } else if android.rom_pick && record.sessions == 0 {
            notes.push(format!("The first time, {} asks for your game. It is at {}", m.name, game.path.display()));
        }
        if let Some(config) = &android.config {
            let file = PathBuf::from(values.fill(&config.file));
            let filled: BTreeMap<String, String> = config.values.iter().map(|(k, v)| (k.clone(), values.fill(v))).collect();
            self::shared::write_config(&file, &filled)?;
        }
        // The game's saves go where the app reads them, and come back from there on return.
        let located = locate(&lib, &m, &game, Some(app))?;
        if unseen && matches!(located, Located::At(_)) {
            // The player just let Romora see what earlier sessions saved there: that comes back
            // before anything is put over it.
            match quiet_sync::settle(app, id).await {
                Ok(quiet_sync::Settled::Synced(report) | quiet_sync::Settled::OutOfReach(report)) => notes.extend(session::before_play(Ok(report), offline)?),
                Ok(quiet_sync::Settled::StillOpen) => {}
                Err(e) => notes.extend(session::before_play(Err(e), offline)?),
            }
        }
        match located {
            Located::At(folder) => notes.extend(folder.put_in_place(&game, &m.name)?),
            Located::NoFolderYet(note) => {
                crate::left_saves::no_folder_yet(&game.save_dir)?;
                notes.extend(unplaced::note(&game.save_dir, &m.name, lib.saves_on_romm()));
                notes.extend(note);
            }
            Located::NotYet(note) | Located::Foreign(note) => {
                notes.push(note);
                notes.extend(crate::left_saves::unreachable_note(&game.save_dir, &m.name));
            }
            Located::Nowhere => notes.extend(crate::left_saves::unreachable_note(&game.save_dir, &m.name)),
        }
        // Mark the accepted launch before handing off: the return can happen in a few
        // seconds, and the window focus event may arrive while this command unwinds. Its
        // saves are marked waiting too: if Android ends Romora during play, its next start
        // syncs them.
        let (_, started_unix) = start_session(app);
        let before = quiet_sync::mark_pending(app, id, started_unix);
        let launch_plain = (!skip_to_game).then(|| spec::intent_without_game(android)).flatten();
        if launch_plain.is_some() && record.sessions == 0 {
            notes.push(launcher_note.clone());
        }
        let intent = spec::intent(launch_plain.as_ref().unwrap_or(android), &values);
        self::android::start_intent(&intent).inspect_err(|_| quiet_sync::restore_pending(app, id, before))?;
        watch_game(app, &game, &android.package, false, &mut notes);
        notes.extend(app.state::<Launcher>().news(id));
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
        } else if let Some((_, mut env)) = image_fallback {
            // The AppImage runs from a folder each release gets anew: a setup that keeps the
            // program's data beside the program would lose it with every update.
            if m.setup.as_ref().is_some_and(|s| !s.needs_program_dir(platform)) {
                let (told, args) = set_up(app, &m, &game, &program, &install_dir, &spec::arg_templates(&build, m.kind, window)).await?;
                env.extend(told);
                (env, args)
            } else {
                (env, args)
            }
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
            let at = bridge::Where { install: &install_dir, program_dir: &cwd, rom: &game.path, system: &game.platform, shared: None, provider: None, app_files: None };
            if saves::has_save(&game.save_dir) {
                bridge::prepare_first_run(&m.saves, platform, &at)?;
            }
            bridge::folder(&m.saves, platform, &at)
        };
        if let Some(bridge) = &emulator_saves {
            notes.extend(bridge::put_in_place(&game.save_dir, bridge, &game.path)?.note(&m.name));
        } else {
            crate::left_saves::no_folder_yet(&game.save_dir)?;
            if !native_owns_saves && handoff_saves.is_none() && bridge::location(&m.saves, platform, &game.platform).is_some() {
                notes.extend(unplaced::note(&game.save_dir, &m.name, false));
            }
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
        notes.extend(app.state::<Launcher>().news(id));
        emit(
            app,
            id,
            Stage::Running,
            name,
            (!notes.is_empty()).then(|| notes.join("\n")),
            None,
        );
        let native_saves = native.as_ref().map(|n| n.saves.clone());
        let detached_in = build.detaches.then(|| install_dir.clone());
        let status = tauri::async_runtime::spawn_blocking(move || {
            process::run_and_wait(&cmd, detached_in.as_deref(), move || {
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
        let collected = match (&handoff, &handoff_saves) {
            (Some(h), Some(s)) => {
                let held = saves::SYNC_LOCK.lock().await;
                Some(h.collect(app, &held, &game, s).await)
            }
            _ => None,
        };
        let failure = match collected {
            Some(collected) => match collected {
                // Another copy is still running (it started a second process): the next
                // session's export picks these saves up.
                Ok(crate::handoff::saves::Collected::Busy) => {
                    log::info!("game {id}: {} still busy after it exited; saves collected next time", m.name);
                    failure
                }
                Ok(_) => failure,
                Err(e) => Some(failure.map_or_else(|| format!("Saves were not collected: {e}"), |f| format!("{f}\nSaves were not collected: {e}"))),
            },
            None => failure,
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
fn watch_game(app: &AppHandle, game: &GameFile, package: &str, close_notice: bool, notes: &mut Vec<String>) {
    if !app.state::<Library>().saves_on_romm() {
        return;
    }
    super::game_watch::start(app, super::game_watch::Watch {
        game_id: game.id.clone(),
        title: game.title.clone(),
        package: package.to_string(),
        close_notice,
    });
    let first = app.state::<Launcher>().records.get(&game.id).sessions == 0;
    if first && !close_notice && !super::game_watch::usage_access() {
        notes.push("To sync saves as soon as you close a game, allow Romora \"Usage access\" in Android's settings (Apps › Special app access).".into());
    }
}
