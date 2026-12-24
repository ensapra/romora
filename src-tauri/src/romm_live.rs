//! Live tests against a real RomM server, run in CI by the `RomM (live)` job.
//!
//! Locally: `node tests/romm/seed.mjs` (needs Docker), export the variables it prints, then
//! `cargo test --manifest-path src-tauri/Cargo.toml romm_live -- --ignored --test-threads=1`.
//! Each test is `#[ignore]` so a plain `cargo test` never needs a server.
use std::collections::HashMap;
use std::path::PathBuf;

use crate::config::RommAuth;
use crate::romm::{self, Rom};
use crate::saves::{self, Romm};

fn server() -> (String, String, String) {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set; run node tests/romm/seed.mjs first"));
    (var("ROMM_TEST_URL"), var("ROMM_TEST_USER"), var("ROMM_TEST_PASSWORD"))
}

fn block<F: std::future::Future>(f: F) -> F::Output {
    tauri::async_runtime::block_on(f)
}

fn sign_in() -> RommAuth {
    let (url, user, pass) = server();
    block(romm::login(&url, &user, &pass)).expect("sign-in works")
}

fn game(auth: &RommAuth, platform: &str) -> Rom {
    let roms = block(romm::list_roms(auth)).expect("lists games");
    roms.into_iter()
        .find(|r| r.platform_slug == platform)
        .unwrap_or_else(|| panic!("seeded {platform} game is missing"))
}

/// The bytes seed.mjs wrote for a test ROM.
fn seeded(size: usize, seed: usize) -> Vec<u8> {
    (0..size).map(|i| ((i * 31 + seed) & 0xff) as u8).collect()
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("romora-live-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
#[ignore]
fn probe_finds_romm_and_its_version() {
    let (url, _, _) = server();
    let info = block(romm::probe(&url)).expect("probe works");
    assert_eq!(info.url, url);
    let version = info.version.expect("RomM reports its version");
    assert!(version.chars().next().is_some_and(|c| c.is_ascii_digit()), "odd version {version}");
}

#[test]
#[ignore]
fn probe_rejects_something_that_isnt_romm() {
    let (url, _, _) = server();
    // The web UI's root answers, but not like the heartbeat.
    assert!(block(romm::probe(&format!("{url}/assets"))).is_err());
}

#[test]
#[ignore]
fn wrong_password_says_so() {
    let (url, user, _) = server();
    let err = block(romm::login(&url, &user, "not the password")).unwrap_err();
    assert_eq!(err, "Wrong username or password");
}

#[test]
#[ignore]
fn expired_token_is_refreshed() {
    let (url, user, pass) = server();
    let mut auth = block(romm::login_oauth(&url, &user, &pass)).expect("sign-in works");
    let spent = auth.clone();
    auth.access_expires_at = 0;
    assert!(block(romm::ensure_fresh(&mut auth)).expect("refresh works"));
    // (The new access token can be byte-identical when issued in the same second, so it isn't compared.)
    assert!(auth.access_expires_at > romm::now());
    block(romm::list_roms(&auth)).expect("the new token works");
    // RomM refresh tokens work once, which is why refreshes are serialised in Library::romm_auth.
    let mut again = RommAuth { access_expires_at: 0, ..spent };
    if let Err(e) = block(romm::ensure_fresh(&mut again)) {
        assert!(e.contains("expired"), "{e}");
    }
}

#[test]
#[ignore]
fn sign_in_keeps_a_client_token_that_never_needs_refreshing() {
    let mut auth = sign_in();
    if !auth.is_client_token() {
        // A RomM without client tokens keeps the refreshable sign-in.
        assert!(!auth.refresh_token.is_empty());
        return;
    }
    assert_eq!(auth.access_expires_at, i64::MAX);
    let id = auth.client_token_id.expect("client token id kept");
    assert!(!block(romm::ensure_fresh(&mut auth)).unwrap(), "client tokens are never refreshed");
    block(romm::list_roms(&auth)).expect("the client token works");
    let with = auth.sign_in_token.clone().expect("the sign-in's own token is kept to revoke with");
    block(romm::revoke_client_token(auth.url.clone(), with, id));
    assert!(block(romm::list_roms(&auth)).is_err(), "a revoked token stops working");
}

#[test]
#[ignore]
fn lists_games_with_platforms_and_sizes() {
    let auth = sign_in();
    let roms = block(romm::list_roms(&auth)).unwrap();
    let gba = roms.iter().find(|r| r.platform_slug == "gba").expect("gba game");
    assert_eq!(gba.fs_name, "Romora Test Quest (World).gba");
    assert_eq!(gba.fs_size_bytes, 3 * 1024 * 1024);
    assert!(roms.iter().any(|r| r.platform_slug == "snes"));
}

#[test]
#[ignore]
fn details_load_without_metadata_providers() {
    let auth = sign_in();
    let rom = game(&auth, "snes");
    block(romm::details(&auth, rom.id)).expect("details load");
}

#[test]
#[ignore]
fn downloads_the_exact_rom_bytes() {
    let auth = sign_in();
    let rom = game(&auth, "snes");
    let bytes = block(async { romm::get(&auth, &romm::content_path(&rom)).await?.bytes().await.map_err(|e| e.to_string()) })
        .expect("downloads");
    assert_eq!(bytes.as_ref(), seeded(512 * 1024, 11).as_slice());
}

/// Resumed downloads ask for the rest of the file with a Range header; RomM must honour it.
#[test]
#[ignore]
fn rom_downloads_can_resume_from_an_offset() {
    let auth = sign_in();
    let rom = game(&auth, "gba");
    let from = 1024 * 1024 + 17;
    let (status, body) = block(async {
        let r = romm::http()
            .get(format!("{}{}", auth.url, romm::content_path(&rom)))
            .bearer_auth(&auth.access_token)
            .header("Range", format!("bytes={from}-"))
            .send()
            .await
            .unwrap();
        (r.status(), r.bytes().await.unwrap())
    });
    assert_eq!(status, reqwest::StatusCode::PARTIAL_CONTENT, "RomM ignored the Range header");
    assert_eq!(body.as_ref(), &seeded(3 * 1024 * 1024, 7)[from..]);
}

#[test]
#[ignore]
fn save_upload_list_download_round_trip() {
    let auth = sign_in();
    let rom = game(&auth, "snes");
    let name = format!("roundtrip-{}.srm", std::process::id());
    let stored = block(romm::upload_save(&auth, rom.id, None, &name, b"first".to_vec())).expect("upload");
    assert_eq!(stored.file_name, name);
    assert_eq!(stored.rom_id, rom.id);

    let listed = block(romm::list_saves(&auth, Some(rom.id))).unwrap();
    let save = listed.iter().find(|s| s.file_name == name).expect("listed");
    assert_eq!(block(romm::download_save(&auth, save)).unwrap(), b"first");

    // Uploading the same name replaces it rather than adding a second save.
    let again = block(romm::upload_save(&auth, rom.id, None, &name, b"second".to_vec())).unwrap();
    let listed = block(romm::list_saves(&auth, Some(rom.id))).unwrap();
    let same: Vec<_> = listed.iter().filter(|s| s.file_name == name).collect();
    assert_eq!(same.len(), 1, "overwrite made a duplicate: {same:?}");
    assert_eq!(block(romm::download_save(&auth, &again)).unwrap(), b"second");
}

/// The whole two-way sync against the real server: a new local save goes up, a change made on
/// another device comes down, and the replaced local copy is backed up.
#[test]
#[ignore]
fn two_way_sync_with_a_real_server() {
    let auth = sign_in();
    let rom = game(&auth, "gba");
    let remote = Romm(auth.clone());
    let root = tmp("sync");
    let dir = saves::game_dir(&root, &rom);
    std::fs::create_dir_all(&dir).unwrap();
    let name = format!("sync-{}.sav", std::process::id());
    std::fs::write(dir.join(&name), b"from this device").unwrap();

    let none = HashMap::new();
    let r = block(saves::sync_rom(&remote, &root, &rom, &none)).unwrap();
    assert!(r.uploaded.iter().any(|u| u.ends_with(&name)), "{r:?}");
    assert!(r.errors.is_empty(), "{r:?}");

    // Nothing changed: the second sync does nothing.
    let r = block(saves::sync_rom(&remote, &root, &rom, &none)).unwrap();
    assert!(r.uploaded.is_empty() && r.downloaded.is_empty(), "{r:?}");

    // Another device uploads a newer save.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    block(romm::upload_save(&auth, rom.id, None, &name, b"from another device".to_vec())).unwrap();
    let r = block(saves::sync_rom(&remote, &root, &rom, &none)).unwrap();
    assert!(r.downloaded.iter().any(|d| d.ends_with(&name)), "{r:?}");
    assert_eq!(std::fs::read(dir.join(&name)).unwrap(), b"from another device");
    let backups = root.join(".romora").join("backups");
    assert!(backups.exists(), "the replaced local save was not backed up");

    let _ = std::fs::remove_dir_all(&root);
}

/// A play session as Play runs it, on two devices with their own emulator folders: the save comes
/// down, goes into the emulator, the game writes a new one, that comes back and goes up, and the
/// other device plays on with it.
#[test]
#[ignore]
fn a_save_travels_from_romm_through_the_emulator_and_back() {
    use crate::catalog::SaveMatching;
    use crate::launcher::bridge::{self, Bridge};

    let auth = sign_in();
    let rom = game(&auth, "psx");
    let remote = Romm(auth.clone());
    let title = format!("Cycle {}", std::process::id());
    let sav = format!("{title}.srm");
    let on_romm = || {
        let listed = block(romm::list_saves(&auth, Some(rom.id))).unwrap();
        let save = listed.iter().find(|s| s.file_name == sav).expect("on RomM").clone();
        block(romm::download_save(&auth, &save)).unwrap()
    };
    let devices = tmp("cycle");
    // Syncs, starts the emulator, plays, syncs again. Returns the save the emulator started with.
    let play = |device: &str, writes: &[u8]| {
        let (root, emulator) = (devices.join(device).join("saves"), devices.join(device).join("emulator"));
        let dir = saves::game_dir(&root, &rom);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&emulator).unwrap();
        let game = emulator.join(format!("{title}.iso"));
        let b = Bridge { dir: emulator.clone(), matching: SaveMatching::Rom, archive: None };
        let sync = || {
            let r = block(saves::sync_rom(&remote, &root, &rom, &HashMap::new())).unwrap();
            assert!(r.errors.is_empty() && r.conflicts.is_empty(), "{device}: {r:?}");
        };
        sync();
        bridge::put_through(&dir, &b, &game, |_| Ok(())).unwrap();
        let started_with = std::fs::read(emulator.join(&sav)).ok();
        // RomM and file systems tell times apart by the second at worst.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let since = std::time::SystemTime::now() - std::time::Duration::from_millis(500);
        std::fs::write(emulator.join(&sav), writes).unwrap();
        bridge::collect(&b, &dir, &game, since).unwrap();
        sync();
        assert_eq!(on_romm(), writes, "{device}: the session's save is on RomM");
        started_with
    };

    assert_eq!(play("desktop", b"level 1"), None, "a first game starts without a save");
    assert_eq!(play("phone", b"level 2").as_deref(), Some(&b"level 1"[..]));
    assert_eq!(play("desktop", b"level 3").as_deref(), Some(&b"level 2"[..]));
    let _ = std::fs::remove_dir_all(&devices);
}

/// A console's BIOS comes from RomM's firmware, checked against RomM's SHA-1, and only once.
#[test]
#[ignore]
fn bios_is_fetched_from_romm_firmware() {
    let auth = sign_in();
    let dir = tmp("bios");
    let saved = block(crate::autosetup::firmware::sync(&auth, "psx", &dir, true)).expect("fetches firmware");
    assert_eq!(saved, 1, "RomM's psx firmware was not found");
    assert_eq!(std::fs::read(dir.join("scph1001.bin")).unwrap(), seeded(64 * 1024, 3));
    let again = block(crate::autosetup::firmware::sync(&auth, "psx", &dir, true)).expect("second sync");
    assert_eq!(again, 0, "a file already there was downloaded again");
    let _ = std::fs::remove_dir_all(&dir);
}
