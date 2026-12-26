use std::path::{Path, PathBuf};

use crate::catalog::{self, Kind, Manifest};
use crate::settings::WindowMode;

use super::*;
use super::adopt::adopt;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("romora-setup-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn duckstation() -> Manifest {
    catalog::tests::profile("duckstation")
}

#[test]
fn bundled_entries_are_valid() {
    // `profile()` panics on an invalid entry; also check setups exist where promised.
    for id in ["duckstation", "pcsx2", "mgba", "ppsspp", "xemu"] {
        let m = catalog::tests::profile(id);
        assert_eq!(m.kind, Kind::Emulator);
        assert!(m.setup.is_some(), "{id} has no [setup]");
    }
}

#[test]
fn rejects_unknown_placeholders_and_bad_portable_names() {
    let mut m = duckstation();
    m.setup.as_mut().unwrap().always.insert("x".into(), toml::Value::String("{bois}".into()));
    assert!(validate(&m).unwrap_err().contains("{bois}"));
    let mut m = duckstation();
    m.setup.as_mut().unwrap().portable = vec!["../x".into()];
    assert!(validate(&m).is_err());
    let mut m = duckstation();
    m.builds[0].args = Some(vec!["{home}/x".into()]);
    assert!(validate(&m).unwrap_err().contains("{home}"), "the player's folders are for config paths only");
    let mut m = duckstation();
    m.builds[0].platform = "android".into();
    assert!(validate(&m).unwrap_err().contains("window"));
}

#[test]
fn rejects_portable_folders_outside_the_install() {
    let mut m = duckstation();
    m.setup.as_mut().unwrap().env.insert("linux-x86_64".into(), [("SHIP_HOME".to_string(), "{home}/soh".to_string())].into());
    assert!(validate(&m).unwrap_err().contains("inside the install"));
    let mut m = duckstation();
    m.setup.as_mut().unwrap().env.insert("linux-x86_64".into(), [("BAD NAME".to_string(), "{program_dir}".to_string())].into());
    assert!(validate(&m).is_err());
    let mut m = duckstation();
    m.setup.as_mut().unwrap().adopt.insert("*".into(), vec![catalog::Adopt { from: "{program_dir}/x".into(), to: "{program_dir}".into(), ..Default::default() }]);
    assert!(validate(&m).unwrap_err().contains("player's folders"));
    let mut m = duckstation();
    m.setup.as_mut().unwrap().adopt.insert("*".into(), vec![catalog::Adopt { from: "{home}/x".into(), to: "{home}/y".into(), ..Default::default() }]);
    assert!(validate(&m).unwrap_err().contains("inside the install"));
}

fn port_launch<'a>(m: &'a Manifest, root: &'a Path, program: &'a Path, install: &'a Path) -> Launch<'a> {
    Launch {
        manifest: m,
        app_version: "",
        platform: "linux-x86_64",
        system: "n64",
        program,
        install,
        rom: program,
        saves: Box::leak(root.join("saves").into_boxed_path()),
        emulators: Box::leak(root.join("emulators").into_boxed_path()),
        bios_dir: Box::leak(root.join("bios").into_boxed_path()),
        achievements: None,
        window: WindowMode::Fullscreen,
    }
}

#[test]
fn ports_keep_their_data_in_the_install_on_every_computer() {
    let root = tmp("port-portable");
    let install = root.join("ports/n64/zelda");
    std::fs::create_dir_all(&install).unwrap();
    let program = install.join("Zelda64Recompiled");
    // N64 recomps: portable.txt beside the program, on Linux too, and their config there.
    let m = catalog::tests::profile("zelda64recomp");
    assert!(configure(&port_launch(&m, &root, &program, &install)).unwrap().is_empty());
    assert!(install.join("portable.txt").is_file());
    assert!(install.join("graphics.json").is_file());
    // HarbourMasters: told by SHIP_HOME.
    let m = catalog::tests::profile("ghostship");
    let env = configure(&port_launch(&m, &root, &program, &install)).unwrap();
    assert_eq!(env, vec![("SHIP_HOME".to_string(), install.to_string_lossy().into_owned())]);
    // Emulators keep Windows-only portable markers.
    let m = duckstation();
    let emu = root.join("emulators/duckstation");
    std::fs::create_dir_all(&emu).unwrap();
    configure(&port_launch(&m, &root, &emu.join("duckstation"), &emu)).unwrap();
    assert!(!emu.join("portable.txt").exists());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn old_data_is_copied_in_once_without_replacing_anything() {
    let root = tmp("adopt");
    let (old, new) = (root.join("appdata/Zelda64Recompiled"), root.join("port"));
    std::fs::create_dir_all(old.join("saves")).unwrap();
    std::fs::write(old.join("saves/file.bin"), b"old save").unwrap();
    std::fs::write(old.join("graphics.json"), b"old").unwrap();
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(new.join("graphics.json"), b"new").unwrap();
    let mut values = Values::default();
    values.set("local_app_data", &root.join("appdata")).set("program_dir", &new);
    let list = [catalog::Adopt { from: "{local_app_data}/Zelda64Recompiled".into(), to: "{program_dir}".into(), ..Default::default() }];
    adopt(&list, &values);
    assert_eq!(std::fs::read(new.join("saves/file.bin")).unwrap(), b"old save");
    assert_eq!(std::fs::read(new.join("graphics.json")).unwrap(), b"new", "files already there win");
    assert_eq!(std::fs::read(old.join("graphics.json")).unwrap(), b"old", "the original stays");
    // Once only: later files in the old place are the player's own business.
    std::fs::write(old.join("later.bin"), b"x").unwrap();
    adopt(&list, &values);
    assert!(!new.join("later.bin").exists());
    // A folder the system lacks is skipped.
    adopt(&[catalog::Adopt { from: "{app_data}/X".into(), to: "{program_dir}".into(), ..Default::default() }], &values);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn wind_waker_hd_brings_earlier_saves_into_one_place() {
    let m = catalog::tests::profile("zeldawwhdrecomp");
    let setup = m.setup.as_ref().unwrap();
    for platform in ["windows-x86_64", "linux-x86_64", "linux-aarch64", "macos-aarch64"] {
        // Where the program is told to keep everything, where its saves are synced from and
        // where earlier ones go are one place, whatever release runs.
        let build = m.build_for(platform).unwrap();
        assert_eq!(build.args.as_deref().unwrap(), ["--data-dir", "{install}/data"], "{platform}");
        let saves = &m.saves.iter().find(|s| s.platform == platform).unwrap().path;
        assert_eq!(saves, "{install}/data/save");
        assert!(setup.adopt_for(platform).iter().any(|a| &a.to == saves && a.if_empty), "{platform}");
        assert!(setup.adopt_for(platform).iter().all(|a| &a.to != saves || a.if_empty), "{platform}");
        assert!(!setup.needs_program_dir(platform), "{platform}: its AppImage would skip the setup");
    }
    // Ports that keep their data beside the program are left as they were in an AppImage.
    let soh = catalog::tests::profile("shipwright");
    assert!(soh.setup.unwrap().needs_program_dir("linux-x86_64"));

    let root = tmp("wwhd");
    let install = root.join("app");
    let old = install.join("WindWakerHD-v0.6.1-windows-x86_64/data");
    std::fs::create_dir_all(old.join("save/user")).unwrap();
    std::fs::create_dir_all(old.join("user")).unwrap();
    std::fs::write(old.join("save/user/cking.sav"), b"hours of play").unwrap();
    std::fs::write(old.join("user/settings.ini"), b"[video]").unwrap();
    let mut values = Values::default();
    values.set("install", &install).set("local_app_data", &root.join("none")).set("app_data", &root.join("none"));
    adopt(setup.adopt_for("windows-x86_64"), &values);
    assert_eq!(std::fs::read(install.join("data/save/user/cking.sav")).unwrap(), b"hours of play");
    assert!(install.join("data/user/settings.ini").is_file());
    assert!(old.join("save/user/cking.sav").is_file());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn an_earlier_releases_folder_is_adopted_whole_or_not_at_all() {
    let root = tmp("adopt-release");
    let install = root.join("app");
    let write = |path: &str, text: &str, age: u64| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let at = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
    };
    // The older release was played last; the newest was only unpacked.
    write("app/Game-v2/data/save/user/slot", "old", 500);
    write("app/Game-v1/data/save/user/slot", "played last", 10);
    std::fs::create_dir_all(install.join("Game-v3")).unwrap();
    write("home/game/save/user/slot", "another install", 1);
    write("home/game/save/user/extra", "another install", 1);
    let mut values = Values::default();
    values.set("install", &install).set("home", &root.join("home"));
    let list = [
        catalog::Adopt { from: "{install}/Game-*/data/save".into(), to: "{install}/data/save".into(), if_empty: true },
        catalog::Adopt { from: "{home}/game/save".into(), to: "{install}/data/save".into(), if_empty: true },
    ];
    adopt(&list, &values);
    assert_eq!(std::fs::read(install.join("data/save/user/slot")).unwrap(), b"played last");
    assert!(!install.join("data/save/user/extra").exists(), "two save folders never mix");
    assert!(install.join("Game-v1/data/save/user/slot").is_file(), "the original stays");
    // A save the player erased on purpose doesn't come back.
    std::fs::remove_dir_all(install.join("data/save/user")).unwrap();
    adopt(&list, &values);
    assert!(!install.join("data/save/user").exists());

    let mut m = duckstation();
    let mut check = |from: &str| {
        m.setup.as_mut().unwrap().adopt.insert("*".into(), vec![catalog::Adopt { from: from.into(), to: "{install}/data".into(), ..Default::default() }]);
        validate(&m)
    };
    assert!(check("{install}/Game-*/data").is_ok());
    for bad in ["{install}/data", "{install}/*/data", "{install}/Game-*/../x"] {
        assert!(check(bad).is_err(), "{bad}");
    }
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn windows_style_setup_writes_portable_config_next_to_the_program() {
    let root = tmp("win");
    let m = duckstation();
    let install = root.join("emulators/duckstation/app");
    std::fs::create_dir_all(&install).unwrap();
    let program = install.join("duckstation-qt-x64-ReleaseLTCG.exe");
    let saves = root.join("saves/psx/Crash");
    let rom = root.join("roms/psx/Crash.chd");
    let bios = root.join("bios").join("psx");
    let l = Launch {
        manifest: &m,
        app_version: "",
        platform: "windows-x86_64",
        system: "psx",
        program: &program,
        install: &install,
        rom: &rom,
        saves: &saves,
        emulators: &root.join("emulators"),
        bios_dir: &bios,
        achievements: None,
        window: WindowMode::Fullscreen,
    };
    let env = configure(&l).unwrap();
    assert!(env.is_empty());
    assert!(install.join("portable.txt").is_file());
    let ini = std::fs::read_to_string(install.join("settings.ini")).unwrap();
    assert_eq!(ini::get(&ini, Some("BIOS"), "SearchDirectory").as_deref(), Some(&*bios.to_string_lossy()));
    assert_eq!(ini::get(&ini, Some("MemoryCards"), "Directory").as_deref(), Some(&*saves.to_string_lossy()));
    assert_eq!(ini::get(&ini, Some("Main"), "SetupWizardIncomplete").as_deref(), Some("false"));
    assert_eq!(ini::get(&ini, Some("Pad1"), "Cross").as_deref(), Some("SDL-0/A"));
    assert!(bios.is_dir() && saves.is_dir());

    // A missing BIOS is reported with the folder to put it in; a file there fixes it.
    let err = check_bios(&m, "psx", &bios, false).unwrap_err();
    assert!(!err.sign_in);
    assert_eq!(err.folder, bios.to_string_lossy());
    assert_eq!(err.missing[0].name, "a PlayStation BIOS");
    assert!(err.message.starts_with("DuckStation needs"), "{}", err.message);
    assert!(check_bios(&m, "psx", &bios, true).unwrap_err().message.contains("Sign in to RomM again"));
    std::fs::write(bios.join("SCPH5501.BIN"), b"x").unwrap();
    assert!(check_bios(&m, "psx", &bios, false).is_ok());
    assert!(uses_bios(&m, "psx") && !uses_bios(&m, "ps2"));
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn linux_setup_uses_its_own_config_folders() {
    let root = tmp("linux");
    let m = duckstation();
    let install = root.join("emulators/duckstation");
    let program = install.join("DuckStation-x64.AppImage");
    let l = Launch {
        manifest: &m,
        app_version: "",
        platform: "linux-x86_64",
        system: "psx",
        program: &program,
        install: &install,
        rom: &root.join("roms/psx/Crash.chd"),
        saves: &root.join("saves/psx/Crash"),
        emulators: &root.join("emulators"),
        bios_dir: &root.join("bios/psx"),
        achievements: None,
        window: WindowMode::Fullscreen,
    };
    // What older Romora kept in `<emulators>/.profiles/<id>/` comes along, and stays there too.
    let legacy = root.join("emulators/.profiles").join(&m.id).join("config/duckstation");
    std::fs::create_dir_all(legacy.join("memcards")).unwrap();
    std::fs::write(legacy.join("memcards/Crash.mcd"), b"save").unwrap();
    let env = configure(&l).unwrap();
    let s = |p: PathBuf| p.to_string_lossy().into_owned();
    assert_eq!(
        env,
        [
            ("XDG_CONFIG_HOME".to_string(), s(install.join("config"))),
            ("XDG_DATA_HOME".to_string(), s(install.join("data"))),
            ("XDG_CACHE_HOME".to_string(), s(install.join("cache"))),
        ]
    );
    assert!(install.join("config/duckstation/settings.ini").is_file());
    assert_eq!(std::fs::read(install.join("config/duckstation/memcards/Crash.mcd")).unwrap(), b"save");
    assert!(legacy.join("memcards/Crash.mcd").is_file());
    assert!(!install.join("portable.txt").exists());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn mac_setup_gives_the_emulator_its_own_home() {
    let root = tmp("mac");
    let m = duckstation();
    let install = root.join("emulators/duckstation");
    let program = install.join("DuckStation.app/Contents/MacOS/DuckStation");
    let l = Launch {
        manifest: &m,
        app_version: "",
        platform: "macos-aarch64",
        system: "psx",
        program: &program,
        install: &install,
        rom: &root.join("roms/psx/Crash.chd"),
        saves: &root.join("saves/psx/Crash"),
        emulators: &root.join("emulators"),
        bios_dir: &root.join("bios/psx"),
        achievements: None,
        window: WindowMode::Fullscreen,
    };
    let env = configure(&l).unwrap();
    let home = install.join("home");
    assert_eq!(env, [("HOME".to_string(), home.to_string_lossy().into_owned())]);
    assert!(home.join("Library/Application Support/DuckStation/settings.ini").is_file());
    // Nothing is written inside the signed app bundle.
    assert!(!install.join("DuckStation.app").exists());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn signed_in_players_are_signed_in_to_emulators() {
    let root = tmp("ra");
    let login = achievements::Login { user: "player".into(), token: "abcdefghijklmnop".into(), login_time: 1700000000 };
    let launch = |id: &str, install: &Path| {
        let m = catalog::tests::profile(id);
        let program = install.join("emu.exe");
        std::fs::create_dir_all(install).unwrap();
        (m, program)
    };

    // DuckStation, portable: sealed token in [Cheevos].
    let install = root.join("emulators/duckstation");
    let (m, program) = launch("duckstation", &install);
    let l = Launch {
        manifest: &m,
        app_version: "",
        platform: "windows-x86_64",
        system: "psx",
        program: &program,
        install: &install,
        rom: &root.join("r.chd"),
        saves: &root.join("s"),
        emulators: &root.join("emulators"),
        bios_dir: &root.join("bios"),
        achievements: Some(&login),
        window: WindowMode::Fullscreen,
    };
    configure(&l).unwrap();
    let ini = std::fs::read_to_string(install.join("settings.ini")).unwrap();
    assert_eq!(ini::get(&ini, Some("Cheevos"), "Enabled").as_deref(), Some("true"));
    assert_eq!(ini::get(&ini, Some("Cheevos"), "Username").as_deref(), Some("player"));
    assert_eq!(ini::get(&ini, Some("Cheevos"), "Token").as_deref(), Some("SGscJDz7RypZ9aN5ohmzog=="));
    assert_eq!(ini::get(&ini, Some("Cheevos"), "LoginTimestamp").as_deref(), Some("1700000000"));

    // PPSSPP: user name in the ini, token in its own file beside it.
    let install = root.join("emulators/ppsspp");
    let (m, program) = launch("ppsspp", &install);
    let l = Launch { manifest: &m, system: "psp", program: &program, install: &install, ..l };
    configure(&l).unwrap();
    let system = install.join("memstick/PSP/SYSTEM");
    let ini = std::fs::read_to_string(system.join("ppsspp.ini")).unwrap();
    assert_eq!(ini::get(&ini, Some("Achievements"), "AchievementsUserName").as_deref(), Some("player"));
    assert_eq!(std::fs::read_to_string(system.join("ppsspp_retroachievements.dat")).unwrap(), "abcdefghijklmnop");

    // Signed out: nothing about achievements is written.
    let install = root.join("emulators/pcsx2");
    let (m, program) = launch("pcsx2", &install);
    let l = Launch { manifest: &m, system: "ps2", program: &program, install: &install, achievements: None, ..l };
    configure(&l).unwrap();
    let ini = std::fs::read_to_string(install.join("inis/PCSX2.ini")).unwrap();
    assert_eq!(ini::get(&ini, Some("Achievements"), "Username"), None);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn rejects_achievement_placeholders_outside_their_table() {
    let mut m = duckstation();
    m.setup.as_mut().unwrap().always.insert("x".into(), toml::Value::String("{ra.token}".into()));
    assert!(validate(&m).unwrap_err().contains("{ra.token}"));
    let mut m = duckstation();
    m.setup.as_mut().unwrap().achievements.as_mut().unwrap().token_file = Some("/abs/file".into());
    assert!(validate(&m).is_err());
}

#[test]
fn switching_games_updates_save_paths_and_keeps_player_settings() {
    for (id, system, section, key) in [
        ("mgba", "gba", "ports.qt", "savegamePath"),
        ("duckstation", "psx", "MemoryCards", "Directory"),
        ("pcsx2", "ps2", "Folders", "MemoryCards"),
    ] {
        for platform in ["windows-x86_64", "linux-x86_64"] {
            let root = tmp(&format!("switch-{id}-{platform}"));
            let m = &catalog::tests::profile(id);
            let install = root.join("emulators with spaces").join(id);
            std::fs::create_dir_all(&install).unwrap();
            let program = install.join("emulator.exe");
            let saves = root.join("saves/Game One");
            let rom = root.join("roms/Game One.rom");
            let emulators = root.join("emulators with spaces");
            let bios = root.join("bios");
            let l = Launch {
                manifest: m, platform, system, program: &program, install: &install,
                app_version: "",
                rom: &rom, saves: &saves, emulators: &emulators, bios_dir: &bios, achievements: None,
                window: WindowMode::Fullscreen,
            };
            configure(&l).unwrap();
            let template = &m.setup.as_ref().unwrap().config[platform];
            let config = PathBuf::from(l.values().fill(template).unwrap());
            let mut text = std::fs::read_to_string(&config).unwrap();
            assert_eq!(ini::get(&text, Some(section), key).as_deref(), Some(&*saves.to_string_lossy()));
            text.push_str("\n[PlayerCustom]\nKeepMe = chosen\n");
            std::fs::write(&config, text).unwrap();

            let other_saves = root.join("saves/Game Two");
            let other_rom = root.join("roms/Game Two.rom");
            configure(&Launch { saves: &other_saves, rom: &other_rom, ..l }).unwrap();
            let text = std::fs::read_to_string(&config).unwrap();
            assert_eq!(ini::get(&text, Some(section), key).as_deref(), Some(&*other_saves.to_string_lossy()));
            assert_eq!(ini::get(&text, Some("PlayerCustom"), "KeepMe").as_deref(), Some("chosen"));
            std::fs::remove_dir_all(root).ok();
        }
    }
}

#[test]
fn platforms_without_a_config_are_left_alone() {
    let root = tmp("none");
    let m = duckstation();
    let l = Launch {
        manifest: &m,
        app_version: "",
        platform: "android",
        system: "psx",
        program: &root.join("x"),
        install: &root,
        rom: &root.join("r.chd"),
        saves: &root.join("s"),
        emulators: &root,
        bios_dir: &root.join("b"),
        achievements: None,
        window: WindowMode::Fullscreen,
    };
    assert!(configure(&l).unwrap().is_empty());
    assert!(!root.join("s").exists());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn ports_get_only_their_window_key_and_only_in_files_they_made() {
    let root = tmp("port-window");
    let m = catalog::tests::profile("shipwright");
    let install = root.join("soh");
    std::fs::create_dir_all(&install).unwrap();
    let program = install.join("soh.exe");
    let (rom, saves, bios) = (root.join("oot.z64"), root.join("saves"), root.join("bios"));
    let launch = |window| Launch {
        manifest: &m,
        app_version: "",
        platform: "windows-x86_64",
        system: "n64",
        program: &program,
        install: &install,
        rom: &rom,
        saves: &saves,
        emulators: &root,
        bios_dir: &bios,
        achievements: None,
        window,
    };
    let file = install.join("shipofharkinian.json");
    configure(&launch(WindowMode::Windowed)).unwrap();
    assert!(!file.exists(), "a file the port has not made yet is left alone");

    std::fs::write(&file, r#"{"ConfigVersion": 3, "Window": {"Fullscreen": {"Enabled": true, "Width": 2560}}}"#).unwrap();
    configure(&launch(WindowMode::Windowed)).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(doc["Window"]["Fullscreen"], serde_json::json!({"Enabled": false, "Width": 2560}));
    assert_eq!(doc["ConfigVersion"], 3);
    configure(&launch(WindowMode::Borderless)).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(doc["Window"]["Fullscreen"]["Enabled"], true);
    assert_eq!(doc["CVars"]["gSettings"]["SdlWindowedFullscreen"], 1);

    // A file the port broke does not stop the game; it is not touched either.
    std::fs::write(&file, "{oops").unwrap();
    configure(&launch(WindowMode::Fullscreen)).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{oops");
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn launch_arguments_can_point_at_a_bios() {
    let root = tmp("args");
    let m = catalog::tests::profile("ares");
    let build = m.build_for("windows-x86_64").unwrap();
    let templates = crate::launcher::arg_templates(build, m.kind, WindowMode::Fullscreen);
    assert_eq!(templates[0], "--fullscreen");
    let program = root.join("ares/ares.exe");
    let launch = |system: &'static str, bios: PathBuf| {
        let (m, program, root) = (&m, &program, &root);
        move |f: &dyn Fn(&Launch) -> Vec<String>| {
            f(&Launch {
                manifest: m,
                app_version: "",
                platform: "windows-x86_64",
                system,
                program,
                install: root,
                rom: &root.join("Wario Land 4 {beta}.gba"),
                saves: root,
                emulators: root,
                bios_dir: &bios,
                achievements: None,
                window: WindowMode::Fullscreen,
            })
        }
    };
    let gba = root.join("bios").join("gba");
    let args = launch("gba", gba.clone())(&|l| fill_args(l, &templates).unwrap());
    assert_eq!(args[2], format!("GameBoyAdvance/Firmware/BIOS.World={}", gba.join("gba_bios.bin").display()));
    assert_eq!(args[3], root.join("Wario Land 4 {beta}.gba").to_string_lossy());
    // Another console's game still gets the GBA BIOS's own folder.
    let args = launch("n64", root.join("bios").join("n64"))(&|l| fill_args(l, &templates).unwrap());
    assert_eq!(args[2], format!("GameBoyAdvance/Firmware/BIOS.World={}", gba.join("gba_bios.bin").display()));

    let mut bad = m.clone();
    bad.builds[0].args = Some(vec!["{bois}".into()]);
    assert!(validate(&bad).unwrap_err().contains("{bois}"));
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn copies_keys_where_the_emulator_wants_them() {
    let root = tmp("place");
    let m = catalog::tests::profile("cemu");
    let install = root.join("emulators/cemu/app");
    std::fs::create_dir_all(&install).unwrap();
    let bios = root.join("bios/wiiu");
    std::fs::create_dir_all(&bios).unwrap();
    std::fs::write(bios.join("keys.txt"), b"abc").unwrap();
    let program = install.join("Cemu.exe");
    let l = Launch {
        manifest: &m,
        app_version: "",
        platform: "windows-x86_64",
        system: "wiiu",
        program: &program,
        install: &install,
        rom: &root.join("roms/wiiu/Game.wua"),
        saves: &root.join("saves/wiiu/Game"),
        emulators: &root.join("emulators"),
        bios_dir: &bios,
        achievements: None,
        window: WindowMode::Fullscreen,
    };
    assert!(configure(&l).unwrap().is_empty());
    // The portable folder turns on Cemu's portable mode; keys.txt goes inside it.
    assert_eq!(std::fs::read(install.join("portable/keys.txt")).unwrap(), b"abc");

    let linux = Launch { platform: "linux-x86_64", ..l };
    let env = configure(&linux).unwrap();
    let data = install.join("data");
    assert_eq!(env[1], ("XDG_DATA_HOME".to_string(), data.to_string_lossy().into_owned()));
    assert_eq!(std::fs::read(data.join("Cemu/keys.txt")).unwrap(), b"abc");
    std::fs::remove_dir_all(root).ok();
}
