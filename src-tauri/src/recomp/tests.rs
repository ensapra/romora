use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("romora-recomp-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("game.rom"), b"my game").unwrap();
        std::fs::create_dir(path.join("install")).unwrap();
        std::fs::write(path.join("install/game.exe"), b"fixture").unwrap();
        std::fs::write(path.join("install/setup.exe"), b"fixture").unwrap();
        Self(path)
    }
    fn load(&self, value: serde_json::Value) -> Result<Setup, String> {
        std::fs::write(self.0.join("install/recomplauncher.json"), serde_json::to_vec(&value).unwrap()).unwrap();
        Setup::load(&self.0.join("install"), &self.0.join("game.rom"), "owner/game")?.ok_or("Missing manifest".into())
    }
    fn paths(&self) -> Paths { Paths::new(&self.0.join("install"), &self.0.join("game.rom")).unwrap() }
}
impl Drop for Fixture { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

#[derive(Default)]
struct FakeHost { commands: Vec<Command>, fail: bool, picks: BTreeMap<String, PathBuf>, asked: Vec<String>, options: BTreeMap<String, bool> }
impl Host for FakeHost {
    fn pick(&mut self, input: &Input) -> Result<Option<PathBuf>, String> { self.asked.push(input.id.clone()); Ok(self.picks.get(&input.id).cloned()) }
    fn option(&mut self, option: &PrepareOption) -> Result<bool, String> { Ok(self.options.get(&option.id).copied().unwrap_or(option.license.is_none())) }
    fn run(&mut self, cmd: &Command) -> Result<(), String> {
        self.commands.push(cmd.clone());
        if self.fail { return Err("Preparation failed".into()); }
        std::fs::write(cmd.cwd.join("recompdata/ready"), b"prepared").map_err(|e| e.to_string())
    }
}

fn profile() -> serde_json::Value {
    serde_json::json!({"format":1,"repo":"owner/game", "inputs":[{"id":"game","label":"Game","formats":[{"type":"file","extensions":["rom"]}]}],"start":{"program":["missing.exe","game.exe"],"args":["--game={input:game}","--data={data}"]}})
}

#[test]
fn launches_with_automatic_game_input_and_runs_preparation_only_until_done() {
    let f = Fixture::new();
    let mut value = profile();
    value["prepare"] = serde_json::json!({"program":["setup.exe"],"args":["--input={input:game}"],"done":["{data}/ready"]});
    let mut setup = f.load(value).unwrap();
    let mut host = FakeHost::default();
    let command = setup.configure(&mut host).unwrap().unwrap();
    assert_eq!(host.commands.len(), 1);
    assert_eq!(command.program, f.0.join("install/game.exe").canonicalize().unwrap());
    assert_eq!(command.cwd, f.0.join("install").canonicalize().unwrap());
    assert!(command.args[0].ends_with("game.rom"));
    assert!(command.env.contains_key("RECOMPLAUNCHER_DATA"));
    setup.configure(&mut host).unwrap();
    assert_eq!(host.commands.len(), 1);
}

#[test]
fn profile_source_can_be_adjacent_to_a_separate_runtime_root() {
    let f = Fixture::new();
    let profile_root = f.0.join("adjacent");
    let runtime_root = f.0.join("runtime");
    std::fs::create_dir_all(&profile_root).unwrap();
    std::fs::create_dir_all(&runtime_root).unwrap();
    std::fs::write(profile_root.join("recomplauncher.json"), serde_json::to_vec(&profile()).unwrap()).unwrap();
    std::fs::write(runtime_root.join("game.exe"), b"runtime executable").unwrap();

    let setup = Setup::load_from(&profile_root, &runtime_root, &f.0.join("game.rom"), "owner/game").unwrap().unwrap();
    assert_eq!(setup.paths.install, runtime_root.canonicalize().unwrap());
    assert_eq!(setup.paths.values["install"], runtime_root.canonicalize().unwrap().to_string_lossy());
    // Data lives under the runtime root. Compare by folder name: macOS and Windows canonical
    // paths differ in spelling (/private/var, \?\) from the ones the test built.
    let data = std::path::PathBuf::from(&setup.default_environment()["RECOMPLAUNCHER_DATA"]);
    assert!(data.components().any(|c| c.as_os_str() == "runtime"), "{}", data.display());
}

#[test]
fn rejects_mismatched_repositories_unknown_versions_and_dependency_cycles() {
    let f = Fixture::new();
    let mut value = profile();
    value["repo"] = "other/game".into();
    assert!(f.load(value).is_err());
    let mut value = profile();
    value["repo"] = "other.dev/other/game".into();
    assert!(f.load(value).is_err());
    let mut value = profile();
    value["repo"] = "https://git.example.dev/Owner/game".into();
    assert!(f.load(value).is_ok(), "a forge address naming the same repository");
    let mut value = profile(); value["format"] = 2.into();
    assert!(f.load(value).is_err());
    let mut value = profile(); value["inputs"][0]["formats"][0]["requires"] = serde_json::json!(["game"]);
    assert!(f.load(value).is_err());
}

#[test]
fn unsupported_checks_stop_setup_before_configuration_or_preparation() {
    let f = Fixture::new();
    let mut value = profile();
    value["inputs"][0]["check"] = serde_json::json!({"iso9660":"GAME.BIN"});
    value["prepare"] = serde_json::json!({"program":["setup.exe"]});
    let mut setup = f.load(value).unwrap();
    let mut host = FakeHost::default();
    assert!(setup.configure(&mut host).is_err());
    assert!(host.commands.is_empty());
}

#[test]
fn configs_preserve_choices_and_apply_manifest_values_and_game_path() {
    let f = Fixture::new();
    std::fs::write(f.0.join("install/settings.toml"), "# player\nfullscreen = false\n").unwrap();
    let mut value = profile();
    value["config"] = serde_json::json!([{"format":"toml","file":[{"path":"{install}/settings.toml"}],"game_path":"game/path","ensure":{"fullscreen":"true","quality":"\"high\""},"always":{"volume":"0.5"},"new":{"only_new":"true"}}]);
    let mut setup = f.load(value).unwrap();
    setup.configure(&mut FakeHost::default()).unwrap();
    let text = std::fs::read_to_string(f.0.join("install/settings.toml")).unwrap();
    let doc: toml::Table = text.parse().unwrap();
    assert!(text.starts_with("# player"));
    assert_eq!(doc["fullscreen"].as_bool(), Some(false));
    assert_eq!(doc["quality"].as_str(), Some("high"));
    assert_eq!(doc["volume"].as_float(), Some(0.5));
    assert!(!doc.contains_key("only_new"));
    assert!(doc["game"]["path"].as_str().unwrap().ends_with("game.rom"));
}

#[test]
fn native_save_tree_round_trips_through_one_archive_without_losing_paths() {
    let f = Fixture::new();
    let save_dir = f.0.join("synced");
    let mut value = profile();
    value["saves"] = serde_json::json!(["{data}/saves", "{data}/slots/*.bin"]);
    let mut setup = f.load(value).unwrap();
    setup.configure(&mut FakeHost::default()).unwrap();
    let data = f.0.join("install/recompdata");
    std::fs::create_dir_all(data.join("saves/profile")).unwrap();
    std::fs::create_dir_all(data.join("slots")).unwrap();
    std::fs::write(data.join("saves/profile/progress"), b"progress").unwrap();
    std::fs::write(data.join("slots/one.bin"), b"slot").unwrap();
    std::fs::write(data.join("slots/ignore.txt"), b"keep").unwrap();
    let bridge = setup.save_bridge(&save_dir, "native-port").unwrap();
    bridge.collect().unwrap();
    let archive = std::fs::read(save_dir.join("native-port.romora-saves.zip")).unwrap();
    bridge.collect().unwrap();
    assert_eq!(archive, std::fs::read(save_dir.join("native-port.romora-saves.zip")).unwrap());
    std::fs::write(data.join("saves/profile/progress"), b"changed").unwrap();
    std::fs::remove_file(data.join("slots/one.bin")).unwrap();
    bridge.restore().unwrap();
    assert_eq!(std::fs::read(data.join("saves/profile/progress")).unwrap(), b"progress");
    assert_eq!(std::fs::read(data.join("slots/one.bin")).unwrap(), b"slot");
    assert_eq!(std::fs::read(data.join("slots/ignore.txt")).unwrap(), b"keep");
}

/// Any port, with nothing but the save folder its profile names.
#[test]
fn a_save_from_anywhere_is_there_at_a_ports_first_start() {
    for (name, files) in [
        ("my backup (3).ZIP", vec![("saves/slot1/game.dat", &b"mine"[..])]),
        ("x.zip", vec![("PortName-win64/recompdata/saves/slot1/game.dat", &b"mine"[..]), ("PortName-win64/readme.txt", b"hi")]),
        ("no folder.zip", vec![("slot1/game.dat", &b"mine"[..])]),
    ] {
        let f = Fixture::new();
        let save_dir = f.0.join("synced");
        std::fs::create_dir_all(&save_dir).unwrap();
        zip(&save_dir.join(name), &files);
        let mut value = profile(); value["saves"] = serde_json::json!(["{data}/saves"]);
        let mut setup = f.load(value).unwrap(); setup.configure(&mut FakeHost::default()).unwrap();
        let saves = setup.save_bridge(&save_dir, "port").unwrap();
        saves.collect().unwrap();
        assert!(saves.restore().unwrap().is_empty());
        assert_eq!(std::fs::read(f.0.join("install/recompdata/saves/slot1/game.dat")).unwrap(), b"mine", "{name}");
        // Packed as Romora's own right away, under the usual name.
        assert!(save_dir.join("port.romora-saves.zip").exists() && save_dir.join(name).exists());
    }
}

/// Longshot as the catalog has it: its save is below a user id its profile doesn't name.
#[test]
fn longshot_starts_with_any_ocarina_save() {
    const USER: &str = "5a3c9e1f0b7d24680000000000000001";
    let entries: Vec<crate::catalog::Manifest> = serde_json::from_str(include_str!("../../../addons/romora/entries.json")).unwrap();
    let m = entries.iter().find(|m| m.id == "longshot").unwrap();
    let game = crate::options::Game { platform: "switch-2".into(), title: "The Legend of Zelda: Ocarina of Time".into(), sha1: None, igdb: None };
    let wants = crate::save_match::wants(&entries, m, "linux-x86_64", &game).unwrap();
    let eden = format!("nand/user/save/0000000000000000/AAAABBBBCCCCDDDDEEEEFFFF00001111/0400486024DEC000");
    for played in [false, true] {
        for folder in ["", USER, &format!("save/{USER}"), "0400486024DEC000", &eden] {
            let f = Fixture::new();
            let save_dir = f.0.join("synced");
            std::fs::create_dir_all(&save_dir).unwrap();
            let mut value = profile(); value["saves"] = serde_json::json!(["{data}/save"]);
            let mut setup = f.load(value).unwrap(); setup.configure(&mut FakeHost::default()).unwrap();
            let saves = setup.save_bridge(&save_dir, "longshot").unwrap();
            let progress = f.0.join(format!("install/recompdata/save/{USER}/slot_00/progress.sav"));
            if played {
                std::fs::create_dir_all(progress.parent().unwrap()).unwrap();
                std::fs::write(&progress, b"played").unwrap();
                saves.collect().unwrap();
            }
            let file = format!("{USER}.zip");
            let name = |n: &str| if folder.is_empty() { n.to_string() } else { format!("{folder}/{n}") };
            zip(&save_dir.join(&file), &[(&name("account.sav"), b"account"), (&name("slot_00/progress.sav"), b"mine")]);
            if played {
                // Its progress stays until the player says otherwise.
                crate::save_match::bring_in(&f.0, &save_dir, &wants).unwrap();
                saves.restore().unwrap();
                assert_eq!(std::fs::read(&progress).unwrap(), b"played");
                crate::save_files::choose(&save_dir, &file).unwrap();
            }
            crate::save_match::bring_in(&f.0, &save_dir, &wants).unwrap();
            assert!(saves.restore().unwrap().is_empty());
            assert_eq!(std::fs::read(&progress).unwrap(), b"mine", "{folder:?}, played: {played}");
            assert_eq!(std::fs::read(progress.with_file_name("../account.sav")).unwrap(), b"account");
        }
    }
}

#[test]
fn a_port_played_before_keeps_its_progress_until_the_player_chooses() {
    let f = Fixture::new();
    let save_dir = f.0.join("synced");
    std::fs::create_dir_all(&save_dir).unwrap();
    let mut value = profile(); value["saves"] = serde_json::json!(["{data}/saves"]);
    let mut setup = f.load(value).unwrap(); setup.configure(&mut FakeHost::default()).unwrap();
    let native = f.0.join("install/recompdata/saves/0123456789abcdef/slot_00/game.dat");
    std::fs::create_dir_all(native.parent().unwrap()).unwrap();
    std::fs::write(&native, b"progress").unwrap();
    // Without the folders above it, and made for another user.
    zip(&save_dir.join("old.zip"), &[("fedcba9876543210/slot_00/game.dat", b"mine")]);
    let saves = setup.save_bridge(&save_dir, "port").unwrap();
    saves.collect().unwrap();
    saves.restore().unwrap();
    assert_eq!(std::fs::read(&native).unwrap(), b"progress");
    let archive = save_dir.join("port.romora-saves.zip");
    let unused = crate::save_match::undecided(&f.0, &archive, true, None, &["{data}/saves".into()]).expect("it isn't forgotten");
    assert_eq!(unused.files[0].file_name, "old.zip");
    crate::save_files::choose(&save_dir, "old.zip").unwrap();
    let progress = std::fs::read(&archive).unwrap();
    saves.restore().unwrap();
    assert!(crate::saves::backed_up_beside(&save_dir, "port.romora-saves.zip", &progress));
    assert_eq!(std::fs::read(&native).unwrap(), b"mine", "where the port's own save was");
    assert!(!f.0.join("install/recompdata/saves/fedcba9876543210").exists());
    assert_eq!(crate::save_match::undecided(&f.0, &archive, true, None, &[]), None);
}

#[test]
fn a_ports_save_from_the_playthrough_left_is_backed_up_and_never_collected() {
    let f = Fixture::new();
    let mut value = profile(); value["saves"] = serde_json::json!(["{data}/saves"]);
    let mut setup = f.load(value).unwrap(); setup.configure(&mut FakeHost::default()).unwrap();
    let save_dir = f.0.join("synced");
    let native = f.0.join("install/recompdata/saves/slot.sav");
    std::fs::create_dir_all(native.parent().unwrap()).unwrap();
    std::fs::write(&native, b"first playthrough").unwrap();
    let saves = setup.save_bridge(&save_dir, "port").unwrap();
    saves.collect().unwrap();
    let archive = save_dir.join("port.romora-saves.zip");
    // The game switches to an empty playthrough: its archive goes, the port's folder is as it was.
    crate::left_saves::note(&save_dir).unwrap();
    std::fs::remove_file(&archive).unwrap();
    saves.collect().unwrap();
    assert!(!archive.exists(), "the save left behind is not the new playthrough's");
    saves.restore().unwrap();
    assert!(!native.exists());
    // A folder per save file, one copy in it.
    let only = |dir: std::path::PathBuf| std::fs::read_dir(dir).unwrap().flatten().next().expect("a backup").path();
    let backup = only(only(save_dir.join(".romora-backups")));
    assert_eq!(crate::save_files::read(&backup).unwrap().files.into_iter().map(|(_, b)| b).collect::<Vec<_>>(), [b"first playthrough".to_vec()]);
    // What is played now is.
    std::fs::create_dir_all(native.parent().unwrap()).unwrap();
    std::fs::write(&native, b"second playthrough").unwrap();
    saves.collect().unwrap();
    assert!(archive.exists());
    saves.restore().unwrap();
    assert_eq!(std::fs::read(&native).unwrap(), b"second playthrough");
}

#[test]
fn changed_or_user_restored_archive_is_not_overwritten_by_prelaunch_collection() {
    let f = Fixture::new();
    let mut value = profile(); value["saves"] = serde_json::json!(["{data}"]);
    let mut setup = f.load(value).unwrap(); setup.configure(&mut FakeHost::default()).unwrap();
    let save_dir = f.0.join("cloud");
    let saves = setup.save_bridge(&save_dir, "port").unwrap();
    let native = f.0.join("install/recompdata/slot.sav");
    std::fs::write(&native, b"new local session").unwrap();
    saves.collect().unwrap();
    let archive = save_dir.join("port.romora-saves.zip");
    let newest = std::fs::read(&archive).unwrap();

    let older_fixture = Fixture::new();
    let mut older_setup = older_fixture.load({ let mut v = profile(); v["saves"] = serde_json::json!(["{data}"]); v }).unwrap();
    older_setup.configure(&mut FakeHost::default()).unwrap();
    let older_native = older_fixture.0.join("install/recompdata/slot.sav");
    std::fs::write(&older_native, b"older restored cloud snapshot").unwrap();
    let older_dir = older_fixture.0.join("cloud");
    older_setup.save_bridge(&older_dir, "port").unwrap().collect().unwrap();
    let restored = std::fs::read(older_dir.join("port.romora-saves.zip")).unwrap();
    assert_ne!(newest, restored);
    std::fs::write(&archive, &restored).unwrap();

    std::fs::write(&native, b"stale local contents").unwrap();
    saves.collect().unwrap();
    assert_eq!(std::fs::read(&archive).unwrap(), restored);
    saves.restore().unwrap();
    assert_eq!(std::fs::read(native).unwrap(), b"older restored cloud snapshot");
}

fn zip(path: &std::path::Path, files: &[(&str, &[u8])]) {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, bytes) in files { zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap(); zip.write_all(bytes).unwrap(); }
    zip.finish().unwrap();
}

#[test]
fn ordinary_zips_and_loose_files_reach_the_ports_save_folder() {
    // What the ZIP holds, a file the port already has, and where the save must end up.
    for (entry, has, lands) in [
        ("saves/profile/save", None, "saves/profile/save"),
        ("Longshot backup/user/saves/profile/save", None, "saves/profile/save"),
        ("profile/save", None, "saves/profile/save"),
        ("save", Some("saves/profile/save"), "saves/profile/save"),
        ("save", None, "saves/save"),
        ("saves", None, "saves/saves"),
        ("backup/options.json", None, "options.json"),
        ("card.gci", None, "cards/card.gci"),
    ] {
        let f = Fixture::new();
        let mut value = profile(); value["saves"] = serde_json::json!(["{data}/other", "{data}/saves", "{data}/options.json", "{data}/cards/*.gci"]);
        let setup = f.load(value).unwrap();
        let data = f.0.join("install/recompdata");
        if let Some(has) = has { let has = data.join(has); std::fs::create_dir_all(has.parent().unwrap()).unwrap(); std::fs::write(has, b"old").unwrap(); }
        if entry == "backup/options.json" { std::fs::create_dir_all(&data).unwrap(); std::fs::write(data.join("options.json"), b"old").unwrap(); }
        // In a ZIP, or as it is.
        if entry.contains('/') { zip(&f.0.join("cloud/uploaded.zip"), &[(entry, b"imported")]); }
        else { std::fs::create_dir_all(f.0.join("cloud")).unwrap(); std::fs::write(f.0.join("cloud").join(entry), b"imported").unwrap(); }
        setup.save_bridge(&f.0.join("cloud"), "port").unwrap().restore().unwrap();
        assert!(f.0.join("cloud/port.romora-saves.zip").is_file());
        assert_eq!(std::fs::read(data.join(lands)).ok().as_deref(), Some(&b"imported"[..]), "{entry} -> {lands}");
    }
}

#[test]
fn a_save_reaches_another_device_and_a_numbered_archive_is_refused() {
    let (a, b) = (Fixture::new(), Fixture::new());
    let declared = || { let mut v = profile(); v["saves"] = serde_json::json!(["{data}/saves", "{install}/saves"]); v };
    let from = a.0.join("install/recompdata/saves/slot/save"); std::fs::create_dir_all(from.parent().unwrap()).unwrap(); std::fs::write(&from, b"one").unwrap();
    std::fs::create_dir_all(a.0.join("install/saves")).unwrap(); std::fs::write(a.0.join("install/saves/save"), b"two").unwrap();
    a.load(declared()).unwrap().save_bridge(&a.0.join("cloud"), "port").unwrap().collect().unwrap();
    std::fs::create_dir_all(b.0.join("cloud")).unwrap();
    std::fs::copy(a.0.join("cloud/port.romora-saves.zip"), b.0.join("cloud/port.romora-saves.zip")).unwrap();
    // This device has a save with a later time: the synced one still wins, the old one stays beside it.
    let to = b.0.join("install/recompdata/saves/slot/save"); std::fs::create_dir_all(to.parent().unwrap()).unwrap(); std::fs::write(&to, b"stale").unwrap();
    let saves = b.load(declared()).unwrap().save_bridge(&b.0.join("cloud"), "port").unwrap();
    saves.collect().unwrap(); saves.restore().unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), b"one");
    assert_eq!(std::fs::read(b.0.join("install/saves/save")).unwrap(), b"two");
    assert_eq!(std::fs::read_dir(to.parent().unwrap()).unwrap().count(), 2);

    zip(&b.0.join("cloud/port.romora-saves.zip"), &[("0/slot/save", b"old layout"), (".romora-times.json", b"{}")]);
    assert!(saves.restore().unwrap_err().contains("older Romora"));
    assert_eq!(std::fs::read(&to).unwrap(), b"one");
    // Importing a save gets past it.
    zip(&b.0.join("cloud/mine.zip"), &[("saves/slot/save", b"imported")]);
    crate::save_files::choose(&b.0.join("cloud"), "mine.zip").unwrap();
    saves.restore().unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), b"imported");
    saves.restore().unwrap();
}

#[test]
fn malformed_duplicate_save_archive_leaves_existing_files_untouched() {
    let f = Fixture::new();
    let mut value = profile(); value["saves"] = serde_json::json!(["{data}"]);
    let setup = f.load(value).unwrap();
    let save_dir = f.0.join("cloud"); std::fs::create_dir(&save_dir).unwrap();
    let saves = setup.save_bridge(&save_dir, "port").unwrap();
    let existing = f.0.join("install/recompdata/save.dat");
    std::fs::create_dir_all(existing.parent().unwrap()).unwrap(); std::fs::write(&existing, b"keep this").unwrap();
    let file = std::fs::File::create(save_dir.join("port.romora-saves.zip")).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("data/save.dat", opts).unwrap(); use std::io::Write; zip.write_all(b"bad replace one").unwrap();
    zip.start_file("data/../escape", opts).unwrap(); zip.write_all(b"invalid path").unwrap();
    zip.finish().unwrap();
    assert!(saves.restore().is_err());
    assert_eq!(std::fs::read(existing).unwrap(), b"keep this");
}

#[test]
fn generated_restore_backups_never_return_to_the_save_archive() {
    let f = Fixture::new();
    let mut value = profile(); value["saves"] = serde_json::json!(["{data}"]);
    let setup = f.load(value).unwrap();
    let native = f.0.join("install/recompdata/save.dat");
    std::fs::create_dir_all(native.parent().unwrap()).unwrap(); std::fs::write(&native, b"first").unwrap();
    let saves = setup.save_bridge(&f.0.join("cloud"), "port").unwrap(); saves.collect().unwrap();
    std::fs::write(&native, b"local edit").unwrap(); saves.restore().unwrap();
    std::fs::write(&native, b"second session").unwrap(); saves.collect().unwrap();
    let file = std::fs::File::open(f.0.join("cloud/port.romora-saves.zip")).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let names: Vec<_> = (0..archive.len()).map(|i| archive.by_index(i).unwrap().name().unwrap().to_string()).collect();
    assert!(names.iter().any(|name| name == "data/save.dat"));
    assert!(!names.iter().any(|name| name.contains("backup") || name.contains("tmp")));
}

#[test]
fn overlapping_save_slots_are_rejected_and_capture_guard_preserves_archive() {
    let f = Fixture::new();
    let mut value = profile(); value["saves"] = serde_json::json!(["{data}", "{data}/nested"]);
    let setup = f.load(value).unwrap();
    assert!(setup.save_bridge(&f.0.join("cloud"), "port").is_err());

    let mut value = profile(); value["saves"] = serde_json::json!(["{data}"]);
    let setup = f.load(value).unwrap();
    let save_dir = f.0.join("cloud");
    let saves = setup.save_bridge(&save_dir, "port").unwrap();
    let native = f.0.join("install/recompdata/save.dat");
    std::fs::create_dir_all(native.parent().unwrap()).unwrap(); std::fs::write(&native, b"before setup").unwrap();
    saves.collect().unwrap();
    let archive = save_dir.join("port.romora-saves.zip");
    let before = std::fs::read(&archive).unwrap();
    saves.block_capture().unwrap();
    std::fs::write(&native, b"default from failed setup").unwrap();
    saves.collect().unwrap();
    assert_eq!(std::fs::read(&archive).unwrap(), before);
    saves.allow_capture().unwrap();
    saves.collect().unwrap();
    assert_ne!(std::fs::read(&archive).unwrap(), before);
}

#[test]
fn wildcard_save_slots_resolve_parent_before_leaf_and_allow_disjoint_declarations() {
    let f = Fixture::new();
    let mut value = profile();
    value["saves"] = serde_json::json!(["{data}/user/*.sav", "{data}/user/settings.toml", "{data}/user/*.state"]);
    let setup = f.load(value).unwrap();
    let user = f.0.join("install/recompdata/user");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(user.join("profile.sav"), b"save").unwrap();
    std::fs::write(user.join("settings.toml"), b"config").unwrap();
    std::fs::write(user.join("profile.state"), b"state").unwrap();
    let saves = setup.save_bridge(&f.0.join("cloud"), "port").unwrap();
    saves.collect().unwrap();
    let file = std::fs::File::open(f.0.join("cloud/port.romora-saves.zip")).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let names: Vec<_> = (0..archive.len()).map(|i| archive.by_index(i).unwrap().name().unwrap().to_string()).collect();
    assert!(names.contains(&"user/profile.sav".to_string()));
    assert!(names.contains(&"settings.toml".to_string()));
    assert!(names.contains(&"user/profile.state".to_string()));

    let mut conflicting = profile();
    conflicting["saves"] = serde_json::json!(["{data}/user/*.sav", "{data}/user/profile.*"]);
    let conflicting = f.load(conflicting).unwrap();
    assert!(conflicting.save_bridge(&f.0.join("cloud-conflict"), "port").unwrap().collect().is_err());
}

#[test]
fn explicit_reconfigure_rebuilds_after_input_and_option_changes() {
    let f = Fixture::new();
    let mut value = profile();
    value["prepare"] = serde_json::json!({
        "program":["setup.exe"], "args":["--game={input:game}"], "done":["{data}/ready"],
        "options":[{"id":"extras","label":"Build extras","args":["--extras"]}]
    });
    let mut setup = f.load(value).unwrap();
    let mut host = FakeHost { options: BTreeMap::from([("extras".into(), false)]), ..Default::default() };
    setup.configure(&mut host).unwrap();
    assert_eq!(host.commands.len(), 1);
    assert!(!host.commands[0].args.iter().any(|arg| arg == "--extras"));

    setup.reconfigure();
    host.options.insert("extras".into(), true);
    std::fs::write(f.0.join("game.rom"), b"changed game").unwrap();
    setup.configure(&mut host).unwrap();
    assert_eq!(host.commands.len(), 2);
    assert!(host.commands[1].args.iter().any(|arg| arg == "--extras"));
}

#[test]
fn paths_reject_traversal_and_missing_placeholders() {
    let f = Fixture::new(); let mut paths = f.paths(); paths.input_ids.insert("missing".into());
    for value in ["../escape", "{data}/../escape", "{install}/sub/../../escape", "C:/escape", "{install}suffix/file"] { assert!(paths.path(value).is_err(), "{value}"); }
    assert!(paths.fill("{input:missing}").is_err());
    assert_eq!(paths.args(&["--key={input:missing}".into(), "--normal".into()]).unwrap(), ["--normal"]);
}

#[test]
fn missing_known_input_is_omitted_but_unknown_input_is_an_error() {
    let f = Fixture::new(); let mut paths = f.paths();
    paths.input_ids.insert("optional".into());
    assert!(paths.args(&["--input={input:optional}".into()]).unwrap().is_empty());
    assert!(paths.args(&["--input={input:typo}".into()]).is_err());
}

#[test]
fn writes_are_confined_to_install_and_port_data_roots() {
    let f = Fixture::new(); let paths = f.paths();
    assert!(paths.writable_path("{home}/save.sav").is_err());
    assert!(paths.writable_path("{config}/settings.toml").is_err());
    assert!(paths.writable_path("{data}/settings.toml").is_ok());
    assert!(paths.writable_path("save.sav").is_ok());
}

#[test]
fn writes_reach_only_the_ports_own_settings_folder() {
    let f = Fixture::new();
    let config = f.0.join("config");
    std::fs::create_dir_all(&config).unwrap();
    let mut paths = f.paths();
    paths.values.insert("config".into(), config.canonicalize().unwrap().to_string_lossy().into_owned());
    paths.values.insert("home".into(), f.0.canonicalize().unwrap().to_string_lossy().into_owned());
    // Without knowing the port, nothing outside the install.
    assert!(paths.writable_path("{config}/Longshot/saves/save").is_err());
    paths.port = Some(super::paths::plain_name("Longshot"));
    assert!(paths.writable_path("{config}/Longshot/saves/save").is_ok());
    assert!(paths.writable_path("{config}\\Longshot\\settings.toml").is_ok());
    assert!(paths.writable_path("{config}/autostart/x.desktop").is_err());
    assert!(paths.writable_path("{config}/settings.toml").is_err());
    assert!(paths.writable_path("{config}").is_err());
    assert!(paths.writable_path("{config}/Longshot/../autostart/x").is_err());
    assert!(paths.writable_path("{home}/Longshot/save").is_err());
    paths.port = Some(super::paths::plain_name("Zelda64Recomp"));
    assert!(paths.writable_path("{config}/Zelda64Recompiled/save").is_ok());
}

#[test]
fn saves_only_manifest_loads_without_native_start_command() {
    let f = Fixture::new();
    let mut setup = f.load(serde_json::json!({"format":1,"saves":["{data}/saves"]})).unwrap();
    assert!(setup.configure(&mut FakeHost::default()).unwrap().is_none());
    assert!(setup.save_bridge(&f.0.join("cloud"), "port").unwrap().collect().is_ok());
}

#[test]
fn cue_inputs_launch_data_track_unless_label_requests_sheet() {
    let f = Fixture::new();
    let data = f.0.join("picked.bin"); std::fs::write(&data, b"image").unwrap();
    let cue = f.0.join("picked.cue"); std::fs::write(&cue, "FILE \"picked.bin\" BINARY\n TRACK 01 MODE1/2048\n INDEX 01 00:00:00\n").unwrap();
    let mut value = profile(); value["inputs"][0]["formats"][0]["extensions"] = serde_json::json!(["cue"]);
    let mut host = FakeHost::default(); host.picks.insert("game".into(), cue.clone());
    let mut setup = f.load(value.clone()).unwrap();
    let command = setup.configure(&mut host).unwrap().unwrap();
    assert!(command.args[0].ends_with("picked.bin"));

    value["inputs"][0]["label"] = "Disc image (.cue)".into();
    let mut setup = f.load(value).unwrap();
    let command = setup.configure(&mut host).unwrap().unwrap();
    assert!(command.args[0].ends_with("picked.cue"));
}

#[cfg(unix)]
#[test]
fn manifest_paths_reject_dangling_symlinks() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let root = f.0.join("install");
    symlink("missing-target", root.join("dangling")).unwrap();
    assert!(paths::relative(&root, "dangling/new-file").is_err());
}

#[cfg(unix)]
#[test]
fn program_entrypoints_allow_only_confined_symlinks() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let install = f.0.join("install");
    symlink("game.exe", install.join("AppRun")).unwrap();
    let paths = Paths::new(&install, &f.0.join("game.rom")).unwrap();
    assert_eq!(paths.program(&["game.AppImage".into()]).unwrap(), install.canonicalize().unwrap().join("AppRun"));
    symlink("../../outside", install.join("outside-link")).unwrap();
    assert!(paths.program(&["outside-link".into()]).is_err());
}

#[test]
fn managed_destinations_update_repeatably_and_keep_modified_user_files() {
    let f = Fixture::new(); let mut value = profile();
    value["inputs"][0]["destination"] = "content/game.rom".into();
    let mut setup = f.load(value).unwrap();
    let command = setup.configure(&mut FakeHost::default()).unwrap().unwrap();
    assert!(command.args[0].ends_with("game.rom"));
    assert!(!command.args[0].contains("content"));
    let copy = f.0.join("install/content/game.rom");
    assert_eq!(std::fs::read(&copy).unwrap(), b"my game");
    std::fs::write(f.0.join("game.rom"), b"new game").unwrap();
    setup.configure(&mut FakeHost::default()).unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), b"new game");
    std::fs::write(&copy, b"player's file").unwrap();
    std::fs::write(f.0.join("game.rom"), b"third game").unwrap();
    assert!(setup.configure(&mut FakeHost::default()).is_err());
    assert_eq!(std::fs::read(&copy).unwrap(), b"player's file");
}

#[test]
fn conditional_inputs_are_requested_only_for_the_selected_format() {
    let f = Fixture::new(); let mut value = profile();
    let key = f.0.join("prod.keys"); std::fs::write(&key, b"private key").unwrap();
    value["inputs"][0]["formats"] = serde_json::json!([{"type":"file","extensions":["rom"],"requires":["key"]},{"type":"file","extensions":["nup"]}]);
    value["inputs"].as_array_mut().unwrap().push(serde_json::json!({"id":"key","label":"Key","role":"key","formats":[{"type":"file","extensions":["keys"]}],"destination":"keys/prod.keys"}));
    value["start"]["args"] = serde_json::json!(["--game={input:game}","--key={input:key}"]);
    let mut setup = f.load(value).unwrap();
    let mut host = FakeHost { picks: BTreeMap::from([("key".into(), key)]), ..Default::default() };
    let command = setup.configure(&mut host).unwrap().unwrap();
    assert_eq!(host.asked, ["key"]);
    assert_eq!(command.args.len(), 2);
    setup.configure(&mut host).unwrap();
    assert_eq!(host.asked.len(), 1);
}

#[test]
fn multi_game_releases_use_only_the_selected_games_inputs_arguments_and_saves() {
    let f = Fixture::new(); let mut value = profile();
    value["inputs"] = serde_json::json!([
        {"id":"red","label":"Red","formats":[{"type":"file"}]},
        {"id":"blue","label":"Blue","formats":[{"type":"file"}]}
    ]);
    value["start"]["args"] = serde_json::json!(["--red={input:red}","--blue={input:blue}"]);
    value["games"] = serde_json::json!([
        {"id":"red","name":"Red Game","inputs":["red"],"args":["--mode=red"],"saves":["{data}/red"]},
        {"id":"blue","name":"Blue Game","inputs":["blue"],"args":["--mode=blue"],"saves":["{data}/blue"]}
    ]);
    let mut setup = f.load(value).unwrap(); let mut host = FakeHost::default();
    setup.select_game("Blue Game", &mut host).unwrap();
    let command = setup.configure(&mut host).unwrap().unwrap();
    assert_eq!(command.args.len(), 2);
    assert!(command.args[0].starts_with("--blue="));
    assert_eq!(command.args[1], "--mode=blue");
    assert_eq!(setup.profile.saves, ["{data}/blue"]);
    assert!(host.asked.is_empty());
}

#[test]
fn preparation_repeats_after_a_release_change_and_failed_picks_survive_retry() {
    let f = Fixture::new(); let mut value = profile();
    value["prepare"] = serde_json::json!({"program":["setup.exe"],"done":["{data}/ready"]});
    let mut setup = f.load(value.clone()).unwrap();
    let mut host = FakeHost { fail: true, ..Default::default() };
    assert!(setup.configure(&mut host).is_err());
    assert!(setup.choice_file.is_file());
    host.fail = false;
    let mut setup = f.load(value.clone()).unwrap(); setup.configure(&mut host).unwrap();
    setup.configure(&mut host).unwrap(); assert_eq!(host.commands.len(), 2);
    value["prepare"]["args"] = serde_json::json!(["--new-release"]);
    let mut changed = f.load(value).unwrap(); changed.configure(&mut host).unwrap();
    assert_eq!(host.commands.len(), 3);
}

#[test]
fn completed_preparation_can_launch_after_its_source_copy_is_removed() {
    let f = Fixture::new(); let mut value = profile();
    value["prepare"] = serde_json::json!({"program":["setup.exe"],"done":["{data}/ready"],"args":["--game={input:game}"]});
    value["start"]["args"] = serde_json::json!(["--data={data}"]);
    let mut setup = f.load(value.clone()).unwrap(); let mut host = FakeHost::default();
    setup.configure(&mut host).unwrap();
    std::fs::remove_file(f.0.join("game.rom")).unwrap();
    let mut setup = f.load(value).unwrap();
    assert!(!setup.needs_original().unwrap());
    setup.configure(&mut host).unwrap(); assert_eq!(host.commands.len(), 1);
}

#[test]
fn known_dump_crc_is_recorded_and_bad_sha256_is_refused() {
    let f = Fixture::new(); let mut value = profile();
    let crc = crc32fast::hash(b"my game");
    value["inputs"][0]["dumps"] = serde_json::json!([{"name":"Test region","size":7,"crc32":format!("{crc:08x}")}]);
    let mut setup = f.load(value.clone()).unwrap(); setup.configure(&mut FakeHost::default()).unwrap();
    assert_eq!(setup.verifications(), ["Verified copy: Test region"]);
    value["inputs"][0]["sha256"] = "0".repeat(64).into();
    assert!(f.load(value).unwrap().configure(&mut FakeHost::default()).is_err());
}

#[test]
fn save_archives_exclude_keys_inputs_caches_and_programs_and_restore_extensionless_files() {
    let f = Fixture::new(); let mut value = profile(); value["saves"] = serde_json::json!(["{data}","{install}/extensionless"]);
    let mut setup = f.load(value).unwrap(); setup.configure(&mut FakeHost::default()).unwrap();
    let data = f.0.join("install/recompdata");
    std::fs::write(data.join("progress.dat"), b"progress").unwrap();
    std::fs::write(data.join("prod.keys"), b"secret").unwrap();
    std::fs::write(data.join("engine.dll"), b"program").unwrap();
    std::fs::create_dir(data.join("cache")).unwrap(); std::fs::write(data.join("cache/data"), b"cache").unwrap();
    let bridge = setup.save_bridge(&f.0.join("saves"), "port").unwrap();
    // This file is created only after the bridge was constructed, as on first launch.
    std::fs::write(f.0.join("install/extensionless"), b"file").unwrap(); bridge.collect().unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(f.0.join("saves/port.romora-saves.zip")).unwrap()).unwrap();
    let mut names = Vec::new(); for i in 0..archive.len() { names.push(archive.by_index(i).unwrap().name().unwrap().into_owned()); }
    assert_eq!(names, ["data/progress.dat", "extensionless"]);
    std::fs::remove_file(f.0.join("install/extensionless")).unwrap(); bridge.restore().unwrap();
    assert_eq!(std::fs::read(f.0.join("install/extensionless")).unwrap(), b"file");
}

#[test]
fn typed_config_placeholders_preserve_windows_paths_quotes_and_arrays() {
    let f = Fixture::new(); let mut paths = f.paths(); paths.values.insert("data".into(), "C:\\Player's games\\a\"b".into());
    let defaults = BTreeMap::from([("paths".into(), "[\"{data}\", \"plain\"]".into())]);
    let text = super::config::apply("toml", "", &defaults, &BTreeMap::new(), &paths).unwrap();
    let parsed: toml::Table = text.parse().unwrap(); assert_eq!(parsed["paths"].as_array().unwrap()[0].as_str(), Some(paths.values["data"].as_str()));
    let text = super::config::apply("json", "{}", &defaults, &BTreeMap::new(), &paths).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap(); assert_eq!(parsed["paths"][0], paths.values["data"]);
}

#[test]
fn iso_checks_and_extraction_read_both_plain_and_raw_sector_images() {
    let f = Fixture::new(); let path = f.0.join("disc.iso"); let bytes = super::fixtures::iso();
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(super::disc::read_file(&path, "iso9660", "HELLO.TXT", 32).unwrap(), b"hello");
    let mut raw = Vec::new(); for sector in bytes.chunks_exact(2048) { raw.extend([0; 16]); raw.extend(sector); raw.extend([0; 288]); }
    let bin = f.0.join("track.bin"); std::fs::write(&bin, raw).unwrap();
    let cue = f.0.join("disc.cue"); std::fs::write(&cue, "FILE \"track.bin\" BINARY\n TRACK 01 MODE1/2352\n INDEX 01 00:00:00\n").unwrap();
    assert_eq!(super::disc::read_file(&cue, "iso9660", "HELLO.TXT", 32).unwrap(), b"hello");
    let out = f.0.join("extracted"); super::disc::extract(&cue, "iso9660", &out).unwrap();
    assert_eq!(std::fs::read(out.join("HELLO.TXT")).unwrap(), b"hello");
}

#[test]
fn xbox_checks_and_extraction_stream_the_filesystem() {
    let f = Fixture::new(); let path = f.0.join("xbox.iso"); std::fs::write(&path, super::fixtures::xbox()).unwrap();
    assert_eq!(super::disc::read_file(&path, "xdvdfs", "HELLO.TXT", 32).unwrap(), b"hello");
    let out = f.0.join("xbox-files"); super::disc::extract(&path, "xdvdfs", &out).unwrap();
    assert_eq!(std::fs::read(out.join("HELLO.TXT")).unwrap(), b"hello");
}

#[test]
fn nup_reads_newest_program_build_id_and_rejects_corrupt_tables() {
    let f = Fixture::new(); let path = f.0.join("game.nup"); let mut bytes = super::fixtures::nup(); std::fs::write(&path, &bytes).unwrap();
    let info = super::nup::read(&path).unwrap(); assert_eq!(info.build_id, "ab".repeat(32)); assert!(info.update);
    bytes[130] ^= 1; std::fs::write(&path, bytes).unwrap(); assert!(super::nup::read(&path).is_err());
}

#[test]
fn cartridge_ids_work_in_all_three_n64_byte_orders() {
    let f = Fixture::new(); let path = f.0.join("cart.rom");
    let mut bytes = vec![0; 128]; bytes[..4].copy_from_slice(b"\x80\x37\x12\x40"); bytes[0x3b..0x3f].copy_from_slice(b"NZSE");
    for order in [0, 1, 2] {
        let mut variant = bytes.clone();
        if order == 1 { variant.chunks_exact_mut(2).for_each(|c| c.swap(0, 1)); }
        if order == 2 { variant.chunks_exact_mut(4).for_each(|c| c.reverse()); }
        std::fs::write(&path, variant).unwrap(); assert_eq!(super::identity::ids(&path).unwrap(), ["NZSE"]);
    }
}

#[test]
fn a_broken_or_foreign_profile_is_unusable_so_other_locations_are_tried() {
    let f = Fixture::new();
    let install = f.0.join("install");
    let load = || Setup::load_from(&install, &install, &f.0.join("game.rom"), "owner/game");
    std::fs::write(install.join("recomplauncher.json"), b"{ not json").unwrap();
    assert!(matches!(load(), Err(LoadError::Unusable(_))));
    std::fs::write(install.join("recomplauncher.json"), br#"{"format": 2}"#).unwrap();
    assert!(matches!(load(), Err(LoadError::Unusable(_))));
    std::fs::write(install.join("recomplauncher.json"), br#"{"format": 1, "repo": "someone/else"}"#).unwrap();
    assert!(matches!(load(), Err(LoadError::ForeignRepo(_))));
    // Projects move and get renamed: a caller can still take the port's own profile.
    assert!(matches!(Setup::load_from_any_repo(&install, &install, &f.0.join("game.rom")), Ok(Some(_))));
}


#[test]
fn fields_from_newer_profile_versions_are_ignored_not_fatal() {
    // Shaped like a real release's profile (Hookshot 3.0.2), which names fields Romora doesn't use yet.
    let f = Fixture::new();
    let setup = f.load(serde_json::json!({
        "$schema": "https://recomplauncher.com/schema/recomplauncher.json",
        "format": 1, "name": "Port", "future": {"anything": true},
        "game": {"kind": "iso_or_folder", "label": "Your copy", "check": {"nup_build_id": "e0f3ccfa"}},
        "start": {"program": ["game.exe"], "args": ["--play"], "cwd": "{install}"},
        "prepare": {"program": ["setup.exe"], "args": ["--prepare", "{game}"], "version": "2", "timeout": 7200,
            "options": [{"id": "dlss", "label": "DLSS", "args": ["--dlss"], "gpu": "nvidia", "os": ["windows"], "icon": "x",
                "license": {"name": "SDK", "url": "https://example.com", "summary": "x"}}]},
        "config": [{"id": "main", "format": "ini", "file": [{"path": "{install}/options.ini", "note": "x"}], "label": "x"}],
        "folders": {"saves": [{"path": "{install}/user", "if": "{install}/user", "label": "x"}]},
        "saves": ["{install}/user"],
        "actions": [{"id": "rebuild", "label": "Rebuild"}]
    }));
    assert!(setup.is_ok(), "{:?}", setup.err());
}

#[test]
fn folders_told_on_the_command_line_stay_in_the_ports_folder() {
    let f = Fixture::new();
    let mut value = profile();
    value["start"]["args"] = serde_json::json!(["--profile", "{config}/Other"]);
    let mut setup = f.load(value).unwrap();
    let real = f.0.join("real-config");
    std::fs::create_dir_all(&real).unwrap();
    setup.paths.values.insert("config".into(), real.to_string_lossy().into_owned());
    setup.paths.values.insert("local".into(), real.to_string_lossy().into_owned());
    setup.keep_told_folders_in_ports().unwrap();
    let install = PathBuf::from(super::paths::plain_os_path(&f.0.join("install").canonicalize().unwrap().to_string_lossy()));
    // Told on the command line: inside the install, writable whatever the folder's name.
    let saves = setup.paths.writable_path("{config}/Other/saves/save").unwrap();
    assert!(saves.starts_with(&install), "{}", saves.display());
    let told = PathBuf::from(&setup.paths.args(&["{config}/Other".into()]).unwrap()[0]);
    assert!(told.starts_with(install.join("recompdata")) && told.ends_with("Other"), "{}", told.display());
    assert_eq!(super::paths::plain_os_path(r"\\?\C:\a"), r"C:\a");
    assert_eq!(super::paths::plain_os_path(r"\\?\UNC\s\a"), r"\\?\UNC\s\a");
    // Not told: still the real folder, and not writable outside the port's own folder.
    assert!(setup.paths.path("{local}/x").unwrap().starts_with(&real));
    assert!(setup.paths.writable_path("{local}/x").is_err());
}

#[test]
fn single_paths_read_as_lists_of_one() {
    // Profiles seen in RecompLauncher's catalog (2026-12-15) give one path where the format lists several.
    let profile: crate::recomp::profile::Profile = serde_json::from_value(serde_json::json!({
        "format": 1,
        "start": {"program": "game.exe"},
        "prepare": {"program": ["build.exe"], "done": "{install}/data/game/super3d_game.dll"},
        "config": [{"format": "ini", "file": "{install}/vc3-data/settings.ini"}],
        "folders": {"saves": "{install}/saves", "config": [{"path": "{config}/x", "if": "{install}/y"}]},
        "saves": "{install}/saves"
    }))
    .unwrap();
    assert_eq!(profile.start.unwrap().program, ["game.exe"]);
    assert_eq!(profile.prepare.unwrap().done, ["{install}/data/game/super3d_game.dll"]);
    assert_eq!(profile.config[0].file[0].path, "{install}/vc3-data/settings.ini");
    assert_eq!(profile.folders["saves"][0].path, "{install}/saves");
    assert_eq!(profile.folders["config"][0].condition.as_deref(), Some("{install}/y"));
    assert_eq!(profile.saves, ["{install}/saves"]);
}
