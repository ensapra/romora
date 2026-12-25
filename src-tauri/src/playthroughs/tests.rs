use super::*;

fn channel(id: &str, label: &str) -> Channel {
    Channel { id: id.into(), label: label.into(), current_snapshot_id: None, current: None, snapshot_count: 0, is_own: true }
}

fn save(name: &str) -> RemoteSave {
    serde_json::from_value(serde_json::json!({ "id": 1, "rom_id": 7, "file_name": name, "file_size_bytes": 1, "updated_at": "2026-12-21T19:18:00Z" })).unwrap()
}

fn remote(current: Option<&str>, archive: Option<&str>) -> ChannelRemote {
    let current = current.map(|n| serde_json::from_value(serde_json::json!({ "id": 3, "created_at": "2026-12-21T19:18:00Z", "save": { "id": 4, "file_name": n } })).unwrap());
    let auth = serde_json::from_value(serde_json::json!({ "url": "http://127.0.0.1:9", "username": "", "access_expires_at": 0 })).unwrap();
    ChannelRemote { auth, file_id: 1, plain_until_first_push: current.is_none(), channel: Mutex::new(Some(Channel { current, ..channel("b", DEFAULT_LABEL) })), archive: archive.map(String::from), implicit: true }
}

const CARD: &str = "dusklight-card-a.romora-saves.zip";
const RAW: &str = "01-GZ2E-gczelda2.gci";

#[test]
fn a_channel_is_for_the_archive_whatever_lies_beside_it() {
    let of = |local: &[&str], current: Option<&str>| {
        let local: Vec<String> = local.iter().map(|n| n.to_string()).collect();
        archive_of(local.iter(), current.map(String::from).as_ref())
    };
    assert_eq!(of(&[RAW, "01-GZ2E-gczelda2 [2026-12-15_22-16-30-182].gci", CARD], None).as_deref(), Some(CARD));
    assert_eq!(of(&[RAW], Some(CARD)).as_deref(), Some(CARD), "a device that doesn't have it yet");
    assert_eq!(of(&["Mario.eep", "Mario.mpk"], None), None);
    assert_eq!(of(&["other.romora-saves.zip", CARD], None), None, "two ports");

    let names = |v: Vec<RemoteSave>| v.into_iter().map(|s| s.file_name).collect::<Vec<_>>();
    let plain = || vec![save(CARD), save(RAW)];
    assert_eq!(names(beside(None, plain(), Some(CARD))), [CARD, RAW], "saves from before channels");
    assert_eq!(beside(Some(save(CARD)), plain(), Some(CARD)).len(), 2, "the channel's, not the plain copy too");
    assert_eq!(names(beside(Some(save("Game.sav")), vec![save("Game.srm")], None)), ["Game.sav"]);
    // RomM's older versions of the channel's save are its history; a later one is an arrival.
    let tagged = |at: &str| -> RemoteSave { serde_json::from_value(serde_json::json!({ "id": 2, "rom_id": 7, "file_name": "dusklight-card-a.romora-saves [2026-12-20_10-00-00-000].zip", "updated_at": at })).unwrap() };
    let older = vec![tagged("2026-12-20T10:00:00Z"), tagged("2026-12-21T19:18:30Z"), save(RAW)];
    assert_eq!(names(beside(Some(save(CARD)), older, Some(CARD))), [RAW, CARD]);
    assert_eq!(beside(Some(save(CARD)), vec![tagged("2026-12-22T08:00:00Z")], Some(CARD)).len(), 2, "uploaded after it");
}

#[test]
fn an_empty_default_channel_wants_the_save_and_a_replaced_file_is_not_gone() {
    let empty = remote(None, Some(CARD));
    assert!(empty.wants(7, CARD) && !empty.wants(7, RAW));
    assert!(empty.can_be_gone(7, CARD));
    let full = remote(Some(CARD), Some(CARD));
    assert!(!full.wants(7, CARD) && !full.can_be_gone(7, RAW));
    // The raw file was the channel's save until the game packed its own.
    assert!(!remote(Some(RAW), Some(CARD)).can_be_gone(7, CARD));
    assert!(remote(Some("Game.sav"), None).can_be_gone(7, "Game.sav"));
}

/// A small RomM: channels with their snapshots, and plain saves.
#[derive(Default)]
struct Romm {
    channels: Vec<(String, String, Vec<i64>)>,
    /// Save id (its snapshot has the same) -> name and bytes.
    saves: BTreeMap<i64, (String, Vec<u8>)>,
    /// What was uploaded where.
    log: Vec<String>,
    /// Requests that start like this fail.
    broken: Vec<String>,
    next: i64,
}

impl Romm {
    fn snapshot(&self, id: i64) -> serde_json::Value {
        let at = crate::launcher::records::iso(1_800_000_000 + id);
        serde_json::json!({ "id": id, "created_at": at, "save": { "id": id, "file_name": self.saves[&id].0 } })
    }

    fn channel(&self, (id, label, history): &(String, String, Vec<i64>)) -> serde_json::Value {
        let current = history.last().map(|s| self.snapshot(*s));
        serde_json::json!({ "id": id, "label": label, "current": current, "current_snapshot_id": history.last(), "snapshot_count": history.len() })
    }

    /// The bytes of a playthrough's save.
    fn save_of(&self, label: &str) -> Option<&[u8]> {
        let (_, _, history) = self.channels.iter().find(|c| c.1 == label)?;
        Some(&self.saves[history.last()?].1)
    }

    fn labels(&self) -> Vec<&str> {
        self.channels.iter().map(|c| c.1.as_str()).collect()
    }

    fn answer(&mut self, line: &str, body: &[u8]) -> Result<Vec<u8>, u16> {
        if self.broken.iter().any(|b| line.starts_with(b.as_str())) { return Err(500); }
        let text = String::from_utf8_lossy(body).into_owned();
        // The value of `"key":"..."` in what was sent.
        let field = |key: &str| text.split(&format!("\"{key}\":\"")).nth(1).and_then(|t| t.split('"').next()).map(String::from);
        let json = if line.starts_with("GET /api/roms/") {
            serde_json::json!({ "files": [{ "id": 5, "file_name": "x" }] })
        } else if line.starts_with("GET /api/channels") {
            // Another account's shared one is listed too.
            let other = serde_json::json!({ "id": "theirs", "label": "theirs", "is_own": false });
            self.channels.iter().map(|c| self.channel(c)).chain([other]).collect::<Vec<_>>().into()
        } else if line.starts_with("POST /api/channels") {
            let label = field("label").unwrap();
            if self.labels().contains(&label.as_str()) { return Err(409); }
            self.channels.push((format!("c{}", self.channels.len()), label, Vec::new()));
            self.channel(self.channels.last().unwrap())
        } else if let Some(id) = line.strip_prefix("GET /api/saves/") {
            return Ok(self.saves[&id.split('/').next().unwrap().parse::<i64>().unwrap()].1.clone());
        } else if line.starts_with("GET /api/snapshots?") {
            let id = line.split("channel_id=").nth(1).unwrap().split('&').next().unwrap();
            self.channels.iter().find(|c| c.0 == id).unwrap().2.iter().rev().map(|s| self.snapshot(*s)).collect::<Vec<_>>().into()
        } else if line.starts_with("POST /api/s") {
            self.next += 1;
            let file = text.split("filename=\"").nth(1).and_then(|t| t.split('"').next()).unwrap().to_string();
            // The part's bytes: from the blank line after its headers to the closing boundary.
            let find = |needle: &[u8], from: usize| from + body[from..].windows(needle.len()).position(|w| w == needle).unwrap();
            let start = find(b"\r\n\r\n", find(b"filename=", 0)) + 4;
            let end = find(b"\r\n--", start);
            self.saves.insert(self.next, (file.clone(), body[start..end].to_vec()));
            if line.starts_with("POST /api/saves") {
                self.log.push(format!("plain {file}"));
                let at = crate::launcher::records::iso(1_800_000_000 + self.next);
                serde_json::json!({ "id": self.next, "rom_id": 7, "file_name": file, "updated_at": at })
            } else {
                self.log.push(format!("channel {file}"));
                let id = field("channel_id").unwrap_or_else(|| {
                    self.channels.push(("default".into(), field("label").unwrap(), Vec::new()));
                    "default".into()
                });
                self.channels.iter_mut().find(|c| c.0 == id).unwrap().2.push(self.next);
                self.snapshot(self.next)
            }
        } else {
            serde_json::json!([])
        };
        Ok(json.to_string().into_bytes())
    }
}

type Shared = std::sync::Arc<Mutex<Romm>>;

fn server(channels: &[(&str, &str)]) -> (RommAuth, Shared) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let channels = channels.iter().map(|(id, label)| (id.to_string(), label.to_string(), Vec::new())).collect();
    let romm = Shared::new(Mutex::new(Romm { channels, ..Default::default() }));
    let state = romm.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let (mut data, mut buf) = (Vec::new(), [0u8; 4096]);
            let (line, start) = loop {
                let n = stream.read(&mut buf).unwrap();
                data.extend_from_slice(&buf[..n]);
                let Some(head) = data.windows(4).position(|w| w == b"\r\n\r\n") else { assert!(n > 0); continue };
                let text = String::from_utf8_lossy(&data[..head]).into_owned();
                let size: usize = text.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                if data.len() >= head + 4 + size || n == 0 { break (text.lines().next().unwrap_or_default().to_string(), head + 4); }
            };
            let (status, body) = match state.locked().answer(&line, &data[start..]) {
                Ok(body) => (200, body),
                Err(status) => (status, Vec::new()),
            };
            let _ = write!(stream, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(&body);
        }
    });
    let auth = serde_json::from_value(serde_json::json!({ "url": url, "username": "", "access_token": "t", "access_expires_at": i64::MAX })).unwrap();
    (auth, romm)
}

fn rom() -> Rom {
    serde_json::from_value(serde_json::json!({ "id": 7, "name": "Zelda", "fs_name": "Zelda.iso", "platform_slug": "ngc" })).unwrap()
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("romora-play-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn the_games_archive_reaches_its_channel_with_raw_files_beside_it() {
    let (root, rom) = (tmp("channel-archive"), rom());
    let dir = saves::game_dir(&root, &rom);
    std::fs::create_dir_all(&dir).unwrap();
    for name in [RAW, "01-GZ2E-gczelda2 [2026-12-15_22-16-30-182].gci", CARD] { std::fs::write(dir.join(name), name).unwrap(); }
    let (auth, romm) = server(&[("c", DEFAULT_LABEL)]);
    let sync = || tauri::async_runtime::block_on(async {
        let remote = remote_for(&auth, &root, &rom).await.unwrap();
        saves::sync_rom(&remote, &root, &rom, &Default::default()).await.unwrap()
    });
    sync();
    let sent = romm.locked().log.clone();
    assert_eq!(sent.iter().filter(|s| s.starts_with("channel ")).collect::<Vec<_>>(), [&format!("channel {CARD}")]);
    assert_eq!(sent.len(), 3);
    // Played: only the new archive goes up, and nothing is asked.
    std::fs::write(dir.join(CARD), b"more progress").unwrap();
    let r = sync();
    assert!(r.gone_from_romm.is_empty() && r.conflicts.is_empty() && r.errors.is_empty());
    assert_eq!(romm.locked().log[3..], [format!("channel {CARD}")]);
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn the_picked_playthrough_else_default() {
    let list = [channel("a", "100%"), channel("b", DEFAULT_LABEL)];
    assert_eq!(chosen(&list, Some("a")).unwrap().id, "a");
    assert_eq!(chosen(&list, None).unwrap().id, "b");
    // A deleted channel must never redirect uploads to default.
    assert!(chosen(&list, Some("gone")).is_none());
    assert!(chosen(&[channel("a", "100%")], None).is_none());
}

// ---------- Changing playthrough ----------

use super::switch::{change, To};
use crate::catalog::SaveMatching;
use crate::launcher::bridge::{collect, put_in_place, put_through, Bridge};

/// One game played in one program, with its saves on a small RomM.
struct Played {
    root: PathBuf,
    /// The program's own save folder.
    program: PathBuf,
    bridge: Bridge,
    rom_file: PathBuf,
    auth: RommAuth,
    romm: Shared,
}

impl Played {
    fn new(name: &str, matching: SaveMatching, archive: Option<&str>) -> Self {
        let (root, program) = (tmp(name), tmp(&format!("{name}-program")));
        let (auth, romm) = server(&[("d", DEFAULT_LABEL)]);
        let bridge = Bridge { dir: program.clone(), matching, archive: archive.map(String::from) };
        Self { root, program, bridge, rom_file: "/games/Zelda.iso".into(), auth, romm }
    }

    fn saves(&self) -> PathBuf { saves::game_dir(&self.root, &rom()) }

    fn change(&self, to: To) -> Result<saves::Report, String> {
        std::fs::create_dir_all(self.saves()).unwrap();
        tauri::async_runtime::block_on(change(&self.auth, &self.root, &rom(), 5, to, &saves::NoTransfers))
    }

    fn sync(&self) {
        tauri::async_runtime::block_on(async {
            let remote = remote_for(&self.auth, &self.root, &rom()).await.unwrap();
            let r = saves::sync_rom(&remote, &self.root, &rom(), &Default::default()).await.unwrap();
            assert!(r.errors.is_empty() && r.conflicts.is_empty() && r.gone_from_romm.is_empty(), "{r:?}");
        })
    }

    /// Before the game: its save goes in. Returns what the program starts with.
    fn start(&self, file: &str) -> Option<Vec<u8>> {
        std::fs::create_dir_all(self.saves()).unwrap();
        put_in_place(&self.saves(), &self.bridge, &self.rom_file).unwrap();
        std::fs::read(self.program.join(file)).ok()
    }

    /// The game saves, closes, and its save comes back for sync.
    fn play(&self, file: &str, bytes: &str) {
        let path = self.program.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
        self.collect();
        self.sync();
    }

    fn collect(&self) -> usize {
        let since = std::time::SystemTime::now() - std::time::Duration::from_secs(5);
        collect(&self.bridge, &self.saves(), &self.rom_file, since).unwrap()
    }

    fn files(&self) -> Vec<String> {
        saves::local_files(&self.saves()).into_keys().collect()
    }

    fn channel(&self, label: &str) -> To {
        To::Channel(self.romm.locked().channels.iter().find(|c| c.1 == label).unwrap().0.clone())
    }

    fn save_of(&self, label: &str) -> Option<Vec<u8>> {
        self.romm.locked().save_of(label).map(<[u8]>::to_vec)
    }
}

impl Drop for Played {
    fn drop(&mut self) {
        for d in [&self.root, &self.program] { let _ = std::fs::remove_dir_all(d); }
    }
}

/// A new playthrough starts with nothing, saves into itself only, and going back brings the
/// old save back, whatever way the program keeps its saves.
fn each_playthrough_keeps_its_own(p: &Played, file: &str) {
    assert_eq!(p.start(file), None);
    p.play(file, "first");
    let first = p.save_of(DEFAULT_LABEL).unwrap();
    p.change(To::New("Nuzlocke".into())).unwrap();
    assert!(p.files().is_empty());
    // Until the next launch the program still has the old save: it isn't the new one's.
    assert_eq!(p.collect(), 0);
    p.sync();
    assert_eq!(p.save_of("Nuzlocke"), None, "nothing leaked into the new playthrough");

    assert_eq!(p.start(file), None, "a new playthrough starts empty");
    assert_eq!(p.collect(), 0);
    p.play(file, "second");
    let second = p.save_of("Nuzlocke").unwrap();
    assert_ne!(first, second);
    assert_eq!(p.save_of(DEFAULT_LABEL).unwrap(), first, "the one left stays as it was");

    p.change(p.channel(DEFAULT_LABEL)).unwrap();
    assert_eq!(p.start(file).unwrap(), b"first");
    assert_eq!(p.collect(), 0, "its own save, unchanged");
    p.change(p.channel("Nuzlocke")).unwrap();
    assert_eq!(p.start(file).unwrap(), b"second");
}

#[test]
fn a_new_playthrough_starts_empty_with_one_save_file() {
    let p = Played::new("raw", SaveMatching::Rom, None);
    std::fs::write(p.program.join("Mario.sav"), b"another game's").unwrap();
    each_playthrough_keeps_its_own(&p, "Zelda.sav");
    assert_eq!(std::fs::read(p.program.join("Mario.sav")).unwrap(), b"another game's");
}

#[test]
fn a_new_playthrough_starts_empty_with_a_save_folder() {
    let p = Played::new("tree", SaveMatching::Tree, Some("port-1.romora-saves.zip"));
    each_playthrough_keeps_its_own(&p, "slot1/game.dat");
    // A file only the other playthrough has is gone too, not left beside the right ones.
    p.play("slot9/extra.dat", "only here");
    p.change(p.channel(DEFAULT_LABEL)).unwrap();
    assert_eq!(p.start("slot1/game.dat").unwrap(), b"first");
    assert!(!p.program.join("slot9").exists());
}

#[test]
fn a_new_playthrough_starts_empty_beside_other_games_folders() {
    let p = Played::new("folders", SaveMatching::GameFolders, Some("psp-savedata.romora-saves.zip"));
    let other = p.program.join("NPJH50017/DATA.BIN");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, b"another game's").unwrap();
    std::fs::File::options().write(true).open(&other).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    each_playthrough_keeps_its_own(&p, "ULUS10041/DATA.BIN");
    p.change(To::New("Third".into())).unwrap();
    assert_eq!(p.start("ULUS10041/DATA.BIN"), None);
    assert!(!p.program.join("ULUS10041").exists(), "an empty folder would look like a broken save");
    assert_eq!(std::fs::read(&other).unwrap(), b"another game's", "never touched");
}

#[test]
fn a_shared_memory_card_goes_only_when_it_is_this_games() {
    let p = Played::new("card", SaveMatching::Changed, None);
    each_playthrough_keeps_its_own(&p, "Mcd001.ps2");
    // Another game saved on the card since: it isn't surely this one's any more.
    std::fs::write(p.program.join("Mcd001.ps2"), b"another game's too").unwrap();
    p.change(To::New("Third".into())).unwrap();
    let put = put_in_place(&p.saves(), &p.bridge, &p.rom_file).unwrap();
    assert!(p.program.join("Mcd001.ps2").is_file() && put.removed.is_empty());
    assert!(put.note("ARMSX2").unwrap().contains("Mcd001.ps2"), "the player is told");
}

#[test]
fn a_program_that_kept_no_folder_gives_its_first_save_to_the_playthrough_in_use() {
    let p = Played::new("fresh", SaveMatching::Tree, Some("port-1.romora-saves.zip"));
    p.start("save");
    p.play("save", "first");
    p.change(To::New("New".into())).unwrap();
    // Played in another program next, one that makes its save folder while it runs.
    let elsewhere = Bridge { dir: p.root.join("made-later"), ..p.bridge.clone() };
    crate::left_saves::no_folder_yet(&p.saves()).unwrap();
    std::fs::create_dir_all(&elsewhere.dir).unwrap();
    std::fs::write(elsewhere.dir.join("save"), b"its own").unwrap();
    assert_eq!(collect(&elsewhere, &p.saves(), &p.rom_file, std::time::UNIX_EPOCH).unwrap(), 1);
    // The first program's folder still isn't.
    std::fs::remove_file(p.saves().join("port-1.romora-saves.zip")).unwrap();
    assert_eq!(p.collect(), 0);
}

#[test]
fn a_save_the_app_did_not_take_is_put_in_again_next_time() {
    let p = Played::new("push", SaveMatching::Rom, None);
    p.start("Zelda.sav");
    p.play("Zelda.sav", "first");
    p.change(To::New("New".into())).unwrap();
    let failed = put_through(&p.saves(), &p.bridge, &p.rom_file, |put| {
        assert_eq!(put.removed, [p.program.join("Zelda.sav")]);
        Err("the app is gone".into())
    });
    assert!(failed.is_err());
    // The app's folder, read again, still has the old save: it is still not this one's.
    std::fs::write(p.program.join("Zelda.sav"), b"first").unwrap();
    assert_eq!(p.collect(), 0);
    assert_eq!(p.start("Zelda.sav"), None);
}

#[test]
fn saves_still_waiting_go_to_the_playthrough_being_left() {
    let p = Played::new("waiting", SaveMatching::Rom, None);
    p.start("Zelda.sav");
    p.play("Zelda.sav", "first");
    // Played again; only collected (what `switch` does first), not synced yet.
    std::fs::write(p.program.join("Zelda.sav"), b"more progress").unwrap();
    assert_eq!(p.collect(), 1);
    p.change(To::New("New".into())).unwrap();
    assert_eq!(p.save_of(DEFAULT_LABEL).unwrap(), b"more progress");
    assert_eq!(p.save_of("New"), None);
}

#[test]
fn a_failed_switch_leaves_everything_as_it_was() {
    let p = Played::new("failed", SaveMatching::Rom, None);
    p.start("Zelda.sav");
    p.play("Zelda.sav", "first");
    p.change(To::New("New".into())).unwrap();
    p.start("Zelda.sav");
    p.play("Zelda.sav", "second");
    let state = || {
        let read = |f: PathBuf| std::fs::read(f).ok();
        let saved_at = p.saves().join("Zelda.sav").metadata().unwrap().modified().unwrap();
        (saved_at, read(p.saves().join("Zelda.sav")), read(p.saves().join(".romora-left.json")), read(path(&p.root)), saves::load_records(&p.root))
    };
    let before = state();
    // The other playthrough's save can't be downloaded.
    p.romm.locked().broken = vec!["GET /api/saves/".into()];
    assert!(p.change(To::Default).is_err());
    assert_eq!(state(), before);
    p.romm.locked().broken.clear();
    assert_eq!(p.start("Zelda.sav").unwrap(), b"second");
    p.change(To::Default).unwrap();
    assert_eq!(p.start("Zelda.sav").unwrap(), b"first");
}

#[test]
fn a_new_playthrough_is_made_only_when_the_switch_can_go_on() {
    let p = Played::new("new", SaveMatching::Rom, None);
    p.start("Zelda.sav");
    std::fs::write(p.program.join("Zelda.sav"), b"first").unwrap();
    p.collect();
    // This device's save can't go up: nothing is made on RomM.
    p.romm.locked().broken = vec!["POST /api/snapshots".into()];
    assert!(p.change(To::New("Run".into())).is_err());
    assert_eq!(p.romm.locked().labels(), [DEFAULT_LABEL]);
    p.romm.locked().broken.clear();
    // One left empty by an earlier try is used, not refused as a duplicate.
    p.romm.locked().channels.push(("left".into(), "Run".into(), Vec::new()));
    p.change(To::New("Run".into())).unwrap();
    assert_eq!(p.romm.locked().labels(), [DEFAULT_LABEL, "Run"]);
    assert_eq!(p.start("Zelda.sav"), None);
    p.play("Zelda.sav", "second");
    // One with saves is.
    p.change(To::Default).unwrap();
    for taken in ["Run", DEFAULT_LABEL] {
        assert!(p.change(To::New(taken.into())).unwrap_err().contains("already"));
    }
    assert_eq!(p.save_of("Run").unwrap(), b"second");
}

#[test]
fn a_first_save_made_without_the_one_on_romm_is_asked_about() {
    let archive = "switch-saves.romora-saves.zip";
    let p = Played::new("never-placed", SaveMatching::GameFolders, Some(archive));
    p.start("GAME/save");
    p.play("GAME/save", "good");
    let good = p.save_of(DEFAULT_LABEL).unwrap();
    // Another device: the save came down, but the emulator had no folder yet to put it in, and
    // makes a save of its own.
    let fresh = Bridge { dir: p.root.join("fresh-install"), ..p.bridge.clone() };
    std::fs::create_dir_all(fresh.dir.join("GAME")).unwrap();
    std::fs::write(fresh.dir.join("GAME/save"), b"new game").unwrap();
    let on_romm = crate::launcher::unplaced::OnRomm { root: p.root.clone(), game: Ok(Some(rom().id)) };
    let bring_back = || crate::launcher::bridge::collect_from(&fresh, &p.saves(), &p.rom_file, &|_| true, &|f, held| on_romm.asks(f, held)).unwrap();
    assert_eq!(bring_back(), 1);
    assert_eq!(bring_back(), 0, "once is enough");
    let sync = |keep: Option<crate::sync::Keep>| tauri::async_runtime::block_on(async {
        let remote = remote_for(&p.auth, &p.root, &rom()).await.unwrap();
        saves::sync_rom(&remote, &p.root, &rom(), &keep.map(|k| (archive.to_string(), k)).into_iter().collect()).await.unwrap()
    });
    let asked = sync(None);
    assert_eq!(asked.conflicts.len(), 1, "{asked:?}");
    assert!(asked.uploaded.is_empty());
    assert_eq!(p.save_of(DEFAULT_LABEL).unwrap(), good, "the good save stays until the player chose");
    assert!(saves::backed_up_beside(&p.saves(), archive, &good));
    // They keep RomM's: it goes in at the next start, and the new one is in the backups.
    assert_eq!(sync(Some(crate::sync::Keep::Romm)).downloaded.len(), 1);
    put_in_place(&p.saves(), &fresh, &p.rom_file).unwrap();
    assert_eq!(std::fs::read(fresh.dir.join("GAME/save")).unwrap(), b"good");
    assert_eq!(bring_back(), 0);
    assert!(sync(None).conflicts.is_empty());
}

#[test]
fn one_history_that_fails_hides_nothing() {
    let p = Played::new("history", SaveMatching::Rom, None);
    p.start("Zelda.sav");
    p.play("Zelda.sav", "first");
    p.change(To::New("New".into())).unwrap();
    let list = || tauri::async_runtime::block_on(views(&p.auth, 5, Some("c1".into())));
    let ok = list().unwrap().unwrap();
    assert_eq!(ok.iter().map(|v| (v.label.as_str(), v.active, v.saves.len(), v.problem.is_some())).collect::<Vec<_>>(), [(DEFAULT_LABEL, false, 1, false), ("New", true, 0, false)]);
    p.romm.locked().broken = vec!["GET /api/snapshots?channel_id=d".into()];
    let partly = list().unwrap().unwrap();
    assert_eq!(partly.iter().map(|v| (v.saves.len(), v.problem.is_some())).collect::<Vec<_>>(), [(1, true), (0, false)], "its current save still shows");
    p.romm.locked().broken = vec!["GET /api/channels".into()];
    assert!(list().is_err(), "a failure is not \"no playthroughs\"");
}
