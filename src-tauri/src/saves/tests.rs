use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use crate::romm::{self, RemoteSave, Rom};
use crate::sync::Keep;

use super::*;
use super::backups::{BACKUPS_PER_FILE, BackupTotal, LOCAL_BACKUPS, LocalCopies, Origin, back_up_beside, backup, backup_dir, backup_files, backup_into, backup_path, checkpoint_local, clear_backups, list_backup_entries, prune_all_backups};
use super::choose::{in_use, use_copy, use_local};
use super::exchange::{Report, sync_rom, sync_rom_reporting};
use super::files::newest_by_name;
use super::import::{Takes, import_name, imported, name_for_emulator, put_imported};

#[test]
fn clearing_backups_deletes_every_backup_and_no_save() {
    let root = std::env::temp_dir().join(format!("romora-clear-backups-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let game = root.join("gba").join("Zelda");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(game.join("Zelda.sav"), b"v1").unwrap();
    back_up_beside(&game, "Zelda.sav", b"v0").unwrap();
    backup_into(&backup_dir(&root, 7, "Zelda.srm"), Origin::Romm, b"remote", 3).unwrap();
    let counted = clear_backups(&root, false);
    assert_eq!(counted, BackupTotal { files: 2, bytes: 8 });
    assert_eq!(clear_backups(&root, true), counted);
    assert_eq!(clear_backups(&root, false), BackupTotal::default());
    assert_eq!(std::fs::read(game.join("Zelda.sav")).unwrap(), b"v1");
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn local_saves_keep_a_backup_of_what_a_newer_save_replaced() {
    let dir = std::env::temp_dir().join(format!("romora-local-copies-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("card.zip"), b"old").unwrap();
    std::fs::write(dir.join("same.sav"), b"same").unwrap();
    let before = LocalCopies::take(&dir);
    std::fs::write(dir.join("card.zip"), b"new").unwrap();
    assert_eq!(before.back_up_replaced().unwrap(), 1);
    let kept = backup_files(&dir.join(LOCAL_BACKUPS).join("card.zip"));
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(&kept[0].2).unwrap(), b"old");
    // Only the newest backups stay, and backups are never read as saves.
    for n in 0..(BACKUPS_PER_FILE + 2) {
        let before = LocalCopies::take(&dir);
        std::fs::write(dir.join("card.zip"), format!("v{n}")).unwrap();
        before.back_up_replaced().unwrap();
    }
    assert_eq!(backup_files(&dir.join(LOCAL_BACKUPS).join("card.zip")).len(), BACKUPS_PER_FILE);
    assert_eq!(local_files(&dir).keys().collect::<Vec<_>>(), ["card.zip", "same.sav"]);
    std::fs::remove_dir_all(dir).ok();
}
use crate::locks::MutexExt;
use std::sync::Mutex;

/// An in-memory RomM.
#[derive(Default)]
struct Fake {
    saves: Mutex<Vec<(RemoteSave, Vec<u8>)>>,
    fetches: Mutex<usize>,
    clock: Mutex<i64>,
    /// A file whose channel is still empty.
    empty_channel: Mutex<Option<String>>,
    /// Files another one took the place of.
    replaced: Mutex<BTreeSet<String>>,
}

impl Fake {
    fn put(&self, rom_id: i64, file: &str, bytes: &[u8]) -> RemoteSave {
        let mut clock = self.clock.locked();
        *clock += 1;
        let updated_at = format!("2026-12-03T10:00:{:02}Z", *clock);
        let mut saves = self.saves.locked();
        saves.retain(|(s, _)| !(s.rom_id == rom_id && s.file_name == file));
        let save = RemoteSave {
            id: *clock,
            rom_id,
            file_name: file.into(),
            emulator: None,
            file_size_bytes: bytes.len() as u64,
            updated_at,
            download_path: None,
            missing_from_fs: false,
        };
        saves.push((save.clone(), bytes.to_vec()));
        save
    }
    fn get(&self, file: &str) -> Option<Vec<u8>> {
        self.saves.locked().iter().find(|(s, _)| s.file_name == file).map(|(_, b)| b.clone())
    }
}

impl Remote for Fake {
    async fn list(&self, rom_id: i64) -> Result<Vec<RemoteSave>, String> {
        Ok(self.saves.locked().iter().filter(|(s, _)| s.rom_id == rom_id).map(|(s, _)| s.clone()).collect())
    }
    async fn fetch(&self, save: &RemoteSave) -> Result<Vec<u8>, String> {
        *self.fetches.locked() += 1;
        self.saves.locked().iter().find(|(s, _)| s.id == save.id).map(|(_, b)| b.clone()).ok_or("gone".into())
    }
    async fn store(&self, rom_id: i64, file: &str, bytes: Vec<u8>) -> Result<RemoteSave, String> {
        *self.empty_channel.locked() = None;
        Ok(self.put(rom_id, file, &bytes))
    }
    fn can_be_gone(&self, _: i64, file: &str) -> bool {
        !self.replaced.locked().contains(file)
    }
    fn wants(&self, _: i64, file: &str) -> bool {
        self.empty_channel.locked().as_deref() == Some(file)
    }
}

fn rom() -> Rom {
    Rom {
        id: 7,
        name: Some("Zelda".into()),
        fs_name: "Zelda (USA).z64".into(),
        platform_slug: "n64".into(),
        platform_display_name: None,
        fs_size_bytes: 0,
        path_cover_small: None,
        path_cover_large: None,
        has_multiple_files: false,
        sha1_hash: None,
        ra_id: None,
        igdb_id: None,
        rom_user: None,
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("romora-saves-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn block<F: std::future::Future>(f: F) -> F::Output {
    tauri::async_runtime::block_on(f)
}

fn sync(fake: &Fake, root: &Path) -> Report {
    block(sync_rom(fake, root, &rom(), &HashMap::new())).unwrap()
}

fn answer(fake: &Fake, root: &Path, file: &str, keep: Keep) -> Report {
    block(sync_rom(fake, root, &rom(), &HashMap::from([(file.to_string(), keep)]))).unwrap()
}

fn set_mtime(path: &Path, secs: i64) {
    let f = std::fs::File::options().write(true).open(path).unwrap();
    f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64)).unwrap();
}

#[test]
fn an_empty_channel_gets_the_save_and_a_replaced_file_is_not_asked_about() {
    let root = tmp("channel");
    let dir = game_dir(&root, &rom());
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["a.zip", "raw.gci"] { std::fs::write(dir.join(name), name).unwrap(); }
    let fake = Fake::default();
    assert_eq!(sync(&fake, &root).uploaded.len(), 2);
    *fake.empty_channel.locked() = Some("a.zip".into());
    assert_eq!(sync(&fake, &root).uploaded, ["Zelda: a.zip"], "the same save, but not in its channel");
    assert!(list_backup_entries(&root, &[rom()]).is_empty(), "nothing was replaced");
    assert!(sync(&fake, &root).uploaded.is_empty());
    fake.saves.locked().retain(|(s, _)| s.file_name != "raw.gci");
    assert_eq!(sync(&fake, &root).gone_from_romm.len(), 1);
    fake.replaced.locked().insert("raw.gci".into());
    let r = sync(&fake, &root);
    assert!(r.gone_from_romm.is_empty() && r.uploaded.is_empty());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn imported_emulator_saves_take_the_game_file_name() {
    let rom = Path::new("/roms/gba/Pokemon Emerald (USA).gba");
    let name = |picked: &str, takes: &Takes| import_name(Path::new(picked), rom, takes).unwrap();
    let file = Takes::File(Some("sav".into()));
    assert_eq!(name("/x/old name.sav", &file), "Pokemon Emerald (USA).sav");
    assert_eq!(name("/x/backup.SRM", &file), "Pokemon Emerald (USA).SRM");
    assert_eq!(name("/x/any.xyz", &file), "Pokemon Emerald (USA).sav");
    assert_eq!(name("/x/any.xyz", &Takes::File(None)), "any.xyz");
    // A port finds its files by their own names.
    assert_eq!(name("/x/zelda.gci", &Takes::Folder), "zelda.gci");
    assert_eq!(name("/x/slot1.sav", &Takes::Folder), "slot1.sav");
    assert!(import_name(Path::new("/x/.hidden"), rom, &file).is_err());
}

#[test]
fn a_zipped_save_is_unpacked_for_an_emulator() {
    let rom = Path::new("/roms/gba/Game.gba");
    let file = Takes::File(Some("sav".into()));
    let zip = crate::save_files::wrap(&[("backup/old.sav", b"save"), ("backup/readme.txt", b"hi")]);
    let names = |r: Result<Vec<(String, Vec<u8>)>, String>| r.map(|f| f.into_iter().map(|(n, _)| n).collect::<Vec<_>>());
    assert_eq!(names(imported(Path::new("/x/a.zip"), zip.clone(), rom, &file)).unwrap(), ["Game.sav"]);
    assert_eq!(names(imported(Path::new("/x/a.zip"), zip.clone(), rom, &Takes::Folder)).unwrap(), ["a.zip"]);
    let two = crate::save_files::wrap(&[("a.sav", b"1"), ("b.sav", b"2")]);
    assert_eq!(names(imported(Path::new("/x/a.zip"), zip.clone(), rom, &Takes::Named)).unwrap(), ["old.sav"]);
    assert!(imported(Path::new("/x/DATA.BIN"), b"x".to_vec(), rom, &Takes::GameFolders).is_err());
    assert!(imported(Path::new("/x/a.zip"), two, rom, &file).is_err());
    assert!(imported(Path::new("/x/a.zip"), b"not a zip".to_vec(), rom, &file).is_err());

    // The same when it came through RomM under another name.
    let dir = tmp("named");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("upload.zip"), &zip).unwrap();
    assert!(name_for_emulator(&dir, rom, "sav", &|e| e == "sav").unwrap());
    assert_eq!(std::fs::read(dir.join("Game.sav")).unwrap(), b"save");
    assert!(!name_for_emulator(&dir, rom, "sav", &|e| e == "sav").unwrap(), "the game has its save now");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_save_in_use_is_marked_and_can_be_changed() {
    let dir = tmp("in-use");
    std::fs::create_dir_all(&dir).unwrap();
    let rom = Path::new("/roms/ngc/Zelda.iso");
    let (card, raw) = ("dusklight-card-a.romora-saves.zip", "01-GZ2E-gczelda2 [2026-12-15_22-16-30-182].gci");
    std::fs::write(dir.join(card), b"zip").unwrap();
    std::fs::write(dir.join(raw), b"raw").unwrap();
    let used = |names: &[&str], takes: &Takes, archive| {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        in_use(&dir, &names, rom, takes, archive).into_iter().collect::<Vec<_>>()
    };
    let pick = |name: &str, takes: &Takes, archive| use_local(&dir, &dir, name, rom, takes, archive, None);
    // A port: exactly one, and picking changes it both ways.
    let port = || used(&[raw, card], &Takes::Folder, Some(card));
    assert_eq!(port(), [card]);
    pick(raw, &Takes::Folder, Some(card)).unwrap();
    assert_eq!(port(), [raw]);
    pick(card, &Takes::Folder, Some(card)).unwrap();
    assert_eq!(port(), [card]);
    assert!(pick(card, &Takes::Folder, Some("other.romora-saves.zip")).is_err());

    // An emulator: the newest format of the game's own save.
    let file = Takes::File(Some("sav".into()));
    assert_eq!(used(&["old.sav", "Zelda.srm", "Zelda.sav"], &file, None), ["Zelda.srm"]);
    assert_eq!(used(&["old.sav"], &file, None), ["old.sav"]);
    std::fs::write(dir.join("Zelda.srm"), b"srm").unwrap();
    std::fs::write(dir.join("old.sav"), b"old").unwrap();
    assert_eq!(pick("old.sav", &file, None).unwrap(), ["Zelda.sav"]);
    assert_eq!(std::fs::read(dir.join("Zelda.sav")).unwrap(), b"old");
    assert!(!dir.join("Zelda.srm").exists() && dir.join(LOCAL_BACKUPS).join("Zelda.srm").is_dir());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn importing_keeps_the_save_it_replaces() {
    let root = tmp("import");
    let dir = root.join("gba/Game");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Game.sav"), b"old").unwrap();
    // On RomM: the old save goes to the backups.
    put_imported(&root, &dir, "Game.sav", b"new", Some(7)).unwrap();
    assert_eq!(std::fs::read(dir.join("Game.sav")).unwrap(), b"new");
    let kept = backup_files(&backup_dir(&root, 7, "Game.sav"));
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(&kept[0].2).unwrap(), b"old");
    // The same file again changes nothing.
    put_imported(&root, &dir, "Game.sav", b"new", Some(7)).unwrap();
    assert_eq!(backup_files(&backup_dir(&root, 7, "Game.sav")).len(), 1);
    // Not on RomM: the old save stays beside it, where sync and emulators ignore it.
    put_imported(&root, &dir, "Game.sav", b"newer", None).unwrap();
    let beside = backup_files(&dir.join(LOCAL_BACKUPS).join("Game.sav"));
    assert_eq!(beside.len(), 1);
    assert_eq!(std::fs::read(&beside[0].2).unwrap(), b"new");
    assert_eq!(local_files(&dir).keys().collect::<Vec<_>>(), ["Game.sav"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn local_checkpoints_keep_changed_saves_without_a_server() {
    let root = tmp("local-checkpoints");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("Game.sav"), b"first").unwrap();
    checkpoint_local(&root).unwrap();
    checkpoint_local(&root).unwrap();
    let backups = root.join(LOCAL_BACKUPS).join("Game.sav");
    assert_eq!(backup_files(&backups).len(), 1);
    std::fs::write(root.join("Game.sav"), b"second").unwrap();
    checkpoint_local(&root).unwrap();
    let kept = backup_files(&backups);
    assert_eq!(kept.len(), 2);
    assert!(kept.iter().any(|(_, _, p)| std::fs::read(p).unwrap() == b"first"));
    assert_eq!(local_files(&root).len(), 1);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn game_folder_uses_platform_and_rom_name() {
    assert_eq!(game_dir(Path::new("/s"), &rom()), Path::new("/s/n64/Zelda (USA)"));
}

#[test]
fn uploads_new_local_save_then_downloads_remote_change() {
    let root = tmp("roundtrip");
    let fake = Fake::default();
    let dir = game_dir(&root, &rom());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Zelda.srm"), b"v1").unwrap();

    let r = sync(&fake, &root);
    assert_eq!(r.uploaded.len(), 1);
    assert_eq!(fake.get("Zelda.srm").unwrap(), b"v1");

    // Nothing changed: no transfer and no download to compare.
    let before = *fake.fetches.locked();
    let r = sync(&fake, &root);
    assert!(r.uploaded.is_empty() && r.downloaded.is_empty());
    assert_eq!(*fake.fetches.locked(), before);

    // Another device uploads: this one downloads it and keeps a backup of v1.
    fake.put(7, "Zelda.srm", b"v2");
    let r = sync(&fake, &root);
    assert_eq!(r.downloaded.len(), 1);
    assert_eq!(std::fs::read(dir.join("Zelda.srm")).unwrap(), b"v2");
    let backups = list_backup_entries(&root, &[rom()]);
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].origin, Origin::Device);
    assert_eq!(std::fs::read(backup_path(&root, &backups[0].id).unwrap()).unwrap(), b"v1");
    std::fs::remove_dir_all(root).ok();
}

/// Remembers what a sync told Downloads.
#[derive(Default)]
struct Seen(Mutex<Vec<String>>);

impl Transfers for Seen {
    fn started(&self, game_id: &str, _: &str, file: &str, upload: bool, _: u64) {
        self.0.locked().push(format!("{} {game_id}/{file}", if upload { "up" } else { "down" }));
    }
    fn finished(&self, game_id: &str, file: &str, result: &Result<(), String>) {
        self.0.locked().push(format!("{} {game_id}/{file}", if result.is_ok() { "done" } else { "failed" }));
    }
}

#[test]
fn each_transfer_shows_in_downloads() {
    let root = tmp("transfers");
    let fake = Fake::default();
    let dir = game_dir(&root, &rom());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Zelda.srm"), b"v1").unwrap();
    let seen = Seen::default();
    block(sync_rom_reporting(&fake, &root, &rom(), &HashMap::new(), &seen)).unwrap();
    fake.put(7, "Zelda.srm", b"v2");
    block(sync_rom_reporting(&fake, &root, &rom(), &HashMap::new(), &seen)).unwrap();
    assert_eq!(*seen.0.locked(), ["up romm:7/Zelda.srm", "done romm:7/Zelda.srm", "down romm:7/Zelda.srm", "done romm:7/Zelda.srm"]);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn older_versions_from_a_playthroughs_history_become_backups() {
    let root = tmp("history");
    let dir = game_dir(&root, &rom());
    let (card, old) = ("card.romora-saves.zip", "card.romora-saves [2026-12-02_09-00-00-000].zip");
    let fake = Fake::default();
    fake.put(7, old, b"v1");
    fake.put(7, card, b"v2");
    // An earlier sync brought RomM's older version too, under its tagged name.
    assert_eq!(sync(&fake, &root).downloaded.len(), 2);
    let made = |path: &Path| saved_at(&root, &[(path, i64::MAX)])[0].as_ref().unwrap().1;
    assert_eq!(made(&dir.join(card)), romm::parse_time("2026-12-03T10:00:02Z").unwrap(), "when RomM got it, not when it arrived");
    // The playthrough lists only its save: the old version is history, not a save of its own.
    fake.saves.locked().retain(|(s, _)| s.file_name != old);
    fake.replaced.locked().insert(old.into());
    let r = sync(&fake, &root);
    assert!(r.uploaded.is_empty() && r.gone_from_romm.is_empty() && r.conflicts.is_empty());
    assert_eq!(local_files(&dir).keys().collect::<Vec<_>>(), [card]);
    let kept = list_backup_entries(&root, &[rom()]);
    assert_eq!(kept.iter().map(|b| (b.file_name.as_str(), b.origin)).collect::<Vec<_>>(), [(card, Origin::Romm)]);
    let path = backup_path(&root, &kept[0].id).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"v1");
    assert_eq!(made(&path), romm::parse_time("2026-12-03T10:00:01Z").unwrap());
    // Nothing comes back on the next sync.
    assert!(sync(&fake, &root).downloaded.is_empty());
    assert_eq!(local_files(&dir).len(), 1);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn downloads_saves_missing_on_device() {
    let root = tmp("fresh");
    let fake = Fake::default();
    fake.put(7, "Zelda.srm", b"cloud");
    fake.put(8, "Other.srm", b"not this game");
    let r = sync(&fake, &root);
    assert_eq!(r.downloaded, vec!["Zelda: Zelda.srm"]);
    assert_eq!(std::fs::read(game_dir(&root, &rom()).join("Zelda.srm")).unwrap(), b"cloud");
    assert!(!game_dir(&root, &rom()).join("Other.srm").exists());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn conflict_waits_for_the_player_and_backs_up_the_other() {
    let root = tmp("conflict");
    let fake = Fake::default();
    let dir = game_dir(&root, &rom());
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Zelda.srm");
    std::fs::write(&file, b"base").unwrap();
    sync(&fake, &root);

    // Both sides change: nothing moves until the player answers, even if one is newer.
    fake.put(7, "Zelda.srm", b"remote edit");
    std::fs::write(&file, b"local edit").unwrap();
    set_mtime(&file, romm::parse_time("2026-12-04T00:00:00Z").unwrap());
    let r = sync(&fake, &root);
    assert_eq!(r.conflicts.len(), 1);
    assert!(r.uploaded.is_empty() && r.downloaded.is_empty());
    assert_eq!(std::fs::read(&file).unwrap(), b"local edit");
    assert_eq!(fake.get("Zelda.srm").unwrap(), b"remote edit");

    // Keep this device's: RomM's copy goes to the backups first.
    let r = answer(&fake, &root, "Zelda.srm", Keep::Device);
    assert_eq!(r.uploaded.len(), 1);
    assert_eq!(fake.get("Zelda.srm").unwrap(), b"local edit");
    let b = list_backup_entries(&root, &[rom()]);
    assert_eq!(b[0].origin, Origin::Romm);
    assert_eq!(std::fs::read(backup_path(&root, &b[0].id).unwrap()).unwrap(), b"remote edit");

    // Again, keeping RomM's: this device's copy goes to the backups first.
    fake.put(7, "Zelda.srm", b"remote again");
    std::fs::write(&file, b"old local").unwrap();
    assert_eq!(sync(&fake, &root).conflicts.len(), 1);
    let r = answer(&fake, &root, "Zelda.srm", Keep::Romm);
    assert_eq!(r.downloaded.len(), 1);
    assert_eq!(std::fs::read(&file).unwrap(), b"remote again");
    assert!(list_backup_entries(&root, &[rom()]).iter().any(|b| b.origin == Origin::Device));
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn a_first_meeting_of_two_different_saves_is_asked() {
    let root = tmp("ask");
    let fake = Fake::default();
    let dir = game_dir(&root, &rom());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Zelda.srm"), b"mine").unwrap();
    fake.put(7, "Zelda.srm", b"theirs");
    let r = sync(&fake, &root);
    assert_eq!(r.conflicts.len(), 1);
    assert_eq!(std::fs::read(dir.join("Zelda.srm")).unwrap(), b"mine");
    assert_eq!(fake.get("Zelda.srm").unwrap(), b"theirs");
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn a_save_gone_from_romm_is_asked_about_then_kept_here() {
    let root = tmp("gone");
    let fake = Fake::default();
    let dir = game_dir(&root, &rom());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Zelda.srm"), b"mine").unwrap();
    assert_eq!(sync(&fake, &root).uploaded.len(), 1);
    fake.saves.locked().clear();

    let r = sync(&fake, &root);
    assert_eq!(r.gone_from_romm.len(), 1);
    assert!(r.uploaded.is_empty());
    // Kept here: not uploaded, and not asked again, even after it changes.
    let r = answer(&fake, &root, "Zelda.srm", Keep::Here);
    assert!(r.uploaded.is_empty() && r.gone_from_romm.is_empty());
    std::fs::write(dir.join("Zelda.srm"), b"played more").unwrap();
    let r = sync(&fake, &root);
    assert!(r.uploaded.is_empty() && r.gone_from_romm.is_empty() && r.conflicts.is_empty(), "{r:?}");
    assert!(fake.get("Zelda.srm").is_none());

    // Upload it again instead.
    let r = answer(&fake, &root, "Zelda.srm", Keep::Device);
    assert!(r.uploaded.is_empty(), "kept here stays kept here: {r:?}");
    std::fs::remove_dir_all(root).ok();
}

/// RomM's time for the fake's saves, in Unix seconds (2026-12-03T10:00:00Z).
const FAKE_EPOCH: i64 = 1_796_292_000;

#[test]
fn tells_save_formats_of_one_game_apart() {
    assert_eq!(save_slot("Wario Land 4 (USA, Europe).SaveRAM").as_deref(), Some("wario land 4 (usa, europe)"));
    assert_eq!(save_slot("Wario Land 4 (USA, Europe).sav").as_deref(), Some("wario land 4 (usa, europe)"));
    assert_eq!(save_slot("Pokemon.rtc"), None, "clock files go with the save, not instead of it");
    assert_eq!(save_slot("Mario.eep"), None);
    assert_eq!(save_slot(".sav"), None);
}

#[test]
fn keeps_one_save_per_game_and_backs_up_the_older_format() {
    let root = tmp("one-save");
    let fake = Fake::default();
    let dir = game_dir(&root, &rom());
    std::fs::create_dir_all(&dir).unwrap();
    // Two emulators wrote their own copy; both reached RomM.
    fake.put(7, "Zelda.sav", b"mgba");
    fake.put(7, "Zelda.SaveRAM", b"bizhawk");
    std::fs::write(dir.join("Zelda.sav"), b"mgba-played").unwrap();
    set_mtime(&dir.join("Zelda.sav"), FAKE_EPOCH + 600);
    std::fs::write(dir.join("Zelda.SaveRAM"), b"bizhawk").unwrap();
    set_mtime(&dir.join("Zelda.SaveRAM"), FAKE_EPOCH - 600);

    let r = answer(&fake, &root, "Zelda.sav", Keep::Device);
    assert_eq!(r.superseded, ["Zelda: Zelda.SaveRAM"]);
    assert_eq!(r.uploaded, ["Zelda: Zelda.sav"]);
    assert!(!dir.join("Zelda.SaveRAM").exists());
    // Nothing is lost: the older copy is in the backups, and RomM's copy is left alone.
    let backups = list_backup_entries(&root, &[rom()]);
    let older = backups.iter().find(|b| b.file_name == "Zelda.SaveRAM").expect("older format backed up");
    assert_eq!(older.origin, Origin::Device);
    assert_eq!(std::fs::read(backup_path(&root, &older.id).unwrap()).unwrap(), b"bizhawk");
    assert_eq!(fake.get("Zelda.SaveRAM").unwrap(), b"bizhawk");

    // The next sync has nothing more to do.
    let r = sync(&fake, &root);
    assert!(r.superseded.is_empty() && r.uploaded.is_empty() && r.downloaded.is_empty());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn a_new_device_downloads_only_the_newest_format() {
    let root = tmp("one-save-fresh");
    let fake = Fake::default();
    fake.put(7, "Zelda.sav", b"old");
    fake.put(7, "Zelda.SaveRAM", b"new");
    let r = sync(&fake, &root);
    assert_eq!(r.downloaded, ["Zelda: Zelda.SaveRAM"]);
    let dir = game_dir(&root, &rom());
    assert!(dir.join("Zelda.SaveRAM").is_file());
    assert!(!dir.join("Zelda.sav").exists());
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn the_player_can_switch_to_another_copy() {
    let root = tmp("use-copy");
    let fake = Fake::default();
    let dir = game_dir(&root, &rom());
    fake.put(7, "Zelda.sav", b"mgba");
    fake.put(7, "Zelda.SaveRAM", b"bizhawk");
    // Synced: BizHawk's newer copy is in use.
    sync(&fake, &root);
    assert!(dir.join("Zelda.SaveRAM").is_file() && !dir.join("Zelda.sav").exists());

    let aside = block(use_copy(&fake, &root, &rom(), "Zelda.sav")).unwrap();
    assert_eq!(aside, ["Zelda.SaveRAM"]);
    let r = sync(&fake, &root);
    assert!(r.superseded.is_empty() && r.downloaded.is_empty(), "the pick stays: {r:?}");
    assert_eq!(std::fs::read(dir.join("Zelda.sav")).unwrap(), b"mgba");
    assert!(!dir.join("Zelda.SaveRAM").exists());
    assert!(list_backup_entries(&root, &[rom()]).iter().any(|b| b.file_name == "Zelda.SaveRAM"));
    // Both stay on RomM; the chosen one is the newest there now.
    assert_eq!(fake.get("Zelda.SaveRAM").unwrap(), b"bizhawk");
    let newest = fake.saves.locked().iter().max_by_key(|(s, _)| s.updated_at.clone()).map(|(s, _)| s.file_name.clone());
    assert_eq!(newest.as_deref(), Some("Zelda.sav"));
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn each_save_file_keeps_its_own_backups_and_lowering_the_limit_prunes() {
    let root = tmp("prune-all");
    for i in 0..(BACKUPS_PER_FILE + 1) {
        backup(&root, 7, "Zelda.sav", Origin::Device, format!("s{i}").as_bytes()).unwrap();
        backup(&root, 7, "Zelda.SaveRAM", Origin::Device, format!("b{i}").as_bytes()).unwrap();
    }
    let count = |f: &str| list_backup_entries(&root, &[rom()]).iter().filter(|b| b.file_name == f).count();
    assert_eq!((count("Zelda.sav"), count("Zelda.SaveRAM")), (BACKUPS_PER_FILE, BACKUPS_PER_FILE));
    prune_all_backups(&root, 2);
    assert_eq!((count("Zelda.sav"), count("Zelda.SaveRAM")), (2, 2));
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn keeps_only_the_newest_backups() {
    let root = tmp("prune");
    for i in 0..(BACKUPS_PER_FILE + 3) {
        backup(&root, 7, "Zelda.srm", Origin::Device, format!("{i}").as_bytes()).unwrap();
    }
    let list = list_backup_entries(&root, &[rom()]);
    assert_eq!(list.len(), BACKUPS_PER_FILE);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn backup_ids_cannot_escape() {
    let root = Path::new("/s");
    assert!(backup_path(root, "7/Zelda.srm/123-device").is_ok());
    assert!(backup_path(root, "../../etc/passwd").is_err());
    assert!(backup_path(root, "7/../x").is_err());
    assert!(backup_path(root, "/etc/passwd/x").is_err());
}

#[test]
fn newest_remote_wins_per_name() {
    let mk = |id, t: &str| RemoteSave {
        id,
        rom_id: 7,
        file_name: "a.srm".into(),
        emulator: None,
        file_size_bytes: 0,
        updated_at: t.into(),
        download_path: None,
        missing_from_fs: false,
    };
    let m = newest_by_name(vec![mk(1, "2026-01-02T00:00:00Z"), mk(2, "2026-01-03T00:00:00Z"), mk(3, "2026-01-01T00:00:00Z")]);
    assert_eq!(m["a.srm"].id, 2);
    let odd = newest_by_name(vec![RemoteSave { file_name: "a:b.srm".into(), ..mk(4, "2026-01-01T00:00:00Z") }]);
    assert!(odd.contains_key("a_b.srm"), "remote names pair with the sanitised local name");
}

/// RomM says a game was "last played" when it gets a save, whenever that save was made.
#[test]
fn an_upload_does_not_count_as_playing() {
    let root = tmp("uploads");
    let dir = game_dir(&root, &rom());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.srm"), b"one").unwrap();
    let time = |t: &str| crate::romm::parse_time(t);
    let played = |said: &str| super::Played::load(&root).of(7, Some(said));
    assert_eq!(played("2026-12-03T10:00:02Z"), time("2026-12-03T10:00:02Z"), "nothing sent yet");

    let fake = Fake::default();
    let mut rom = rom();
    rom.rom_user = serde_json::from_str(r#"{"last_played":"2026-12-01T08:00:00Z"}"#).unwrap();
    let send = |rom: &Rom| tauri::async_runtime::block_on(sync_rom(&fake, &root, rom, &HashMap::new())).unwrap();
    assert_eq!(send(&rom).uploaded.len(), 1);
    assert_eq!(played("2026-12-03T10:00:02Z"), time("2026-12-01T08:00:00Z"), "the upload's time");
    assert_eq!(played("2026-12-03T12:00:00Z"), time("2026-12-03T12:00:00Z"), "played elsewhere since");
    assert_eq!(super::Played::load(&root).of(8, Some("2026-12-03T10:00:02Z")), time("2026-12-03T10:00:02Z"), "another game");

    // Sent again, with RomM's list now holding the first upload's time.
    rom.rom_user = serde_json::from_str(r#"{"last_played":"2026-12-03T10:00:02Z"}"#).unwrap();
    std::fs::write(dir.join("a.srm"), b"two").unwrap();
    assert_eq!(send(&rom).uploaded.len(), 1);
    assert_eq!(played("2026-12-03T10:00:03Z"), time("2026-12-01T08:00:00Z"));
    std::fs::remove_dir_all(root).ok();
}
