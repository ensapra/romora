# Testing Romora

The platform capability contract and its evidence level are maintained in
[PLATFORM-ACCEPTANCE.md](PLATFORM-ACCEPTANCE.md). Native compilation and automated tests prove
the shared workflows and platform boundaries; they do not replace the Android, macOS or release
device checks below.

## Automated

| Suite | What it covers | Run it | In CI |
| --- | --- | --- | --- |
| Vitest | UI logic such as search matching | `npm run test:unit` | Windows, Linux |
| Rust unit tests | Addons, ranking, save sync logic (fake RomM), launcher arguments, storage moves, settings | `cargo test --manifest-path src-tauri/Cargo.toml` | Windows, Linux |
| Command contract | Every command the UI calls exists in Rust, gets the argument names Rust expects, and has a mock | `npm run test:contract` | Windows, Linux |
| UI tests (Playwright) | The real UI in Chromium with the preview's mock backend: welcome, library, download picker, cancel, play, game info, ways to play, saves (sync, conflicts, backups), store, settings, GitHub sign-in, global search (Ctrl+K, typos, console names), controller (fake gamepad: Xbox and Switch layouts, focus, bumpers, Start, ignored while a game is in front, Android key copies), keyboard, phone layout | `npm run test:ui` (`-- --headed` to watch, `-- --ui` to debug) | Linux |
| RomM live tests | Romora's RomM client and two-way save sync against a real RomM 5.4.1 in Docker: probe, sign-in, wrong password, token refresh, game list, details, exact ROM bytes, resumable downloads (HTTP Range), save upload / overwrite / download, full sync both ways with backups, a save's whole trip through a play session on two devices (RomM → emulator folder → played → RomM), BIOS fetched from RomM firmware and checksum-checked | `npm run test:romm` (needs Docker), then `node tests/romm/seed.mjs --down` | Linux |

The UI tests run against `src/lib/api/mock/`. When a command is added to `src/lib/api/api.ts`, give it a case in the mock or the contract test fails. Any console error in the page fails a UI test.

## By hand, on real devices

These can't be checked in CI. Tick them off on each release candidate, newest first. Note the Romora version and the device.

### Windows and Linux install and updates

- [ ] Fresh install from the release page: Windows setup `.exe`, Linux AppImage (mark executable, run). App opens, title bar buttons work, window drags and double-click maximises.
- [ ] `SHA256SUMS.txt` matches the downloaded file (`certutil -hashfile <file> SHA256` / `sha256sum <file>`).
- [ ] Updater: install version N, publish N+1, start N. "Romora N+1 is available" shows, Update downloads, Restart now installs and comes back as N+1 with settings, sign-ins and games kept.
- [ ] Updater with "download in background" on: the download happens by itself, only Restart is asked.
- [ ] Uninstall leaves the games, saves, emulators and recomps folders in place.

### Real RomM server

- [ ] Welcome: type the address the way you open RomM in a browser (with and without `https://`, with a port, with `/api` at the end). A typo gives a clear error.
- [ ] Sign in with your account; a wrong password says so. An account without save permission can still browse.
- [ ] Library shows every platform with artwork; Refresh picks up a game added on RomM.
- [ ] Download a large game (1 GB+). Pull the network cable halfway: the download stops with a message, and a retry continues from where it was rather than starting over (needs the downloads manager).
- [ ] Multi-file game (a folder on RomM) downloads and plays.
- [ ] Saves: play, close the game, see the save on RomM's web UI. Change it from another device, start the game again here: the newer save is used and the old one is in Backups.
- [ ] Save conflicts: change the save on both sides, press Play, see "Which … save do you keep?", settle it both ways. Turn RomM off, press Play, see "RomM can't be reached".
- [ ] BIOS / firmware from RomM is fetched the first time a console that needs it is played (PlayStation), and the game starts.
- [ ] Leave Romora open past the token lifetime (or overnight): browsing and syncing still work without signing in again.

### Playing (per emulator and recomp, Windows and Linux)

- [ ] Download with the picker: the recommended option is preselected; "Download both" installs the emulator too.
- [ ] Play starts the right program with the game, Romora's banner says Playing, input goes to the game only.
- [ ] Closing the game: hours played go up (sessions under 10 s don't count), saves sync.
- [ ] Emulator settings from auto-setup are used (save folder, BIOS path, controller works without mapping).
- [ ] A recomp that needs the ROM file shows where it is the first time.

### Android (APK on a phone or handheld)

- [ ] Install the APK (allow unknown sources). Updating over an older APK works without uninstalling (needs release signing).
- [ ] Portrait and landscape both lay out; nothing scrolls sideways.
- [ ] Controller (Bluetooth or built-in): d-pad and A move and select exactly once; B and the back gesture go back inside Romora and never close it from a sub-screen; bumpers switch tabs; Start opens Settings.
- [ ] Touch works everywhere a controller does.
- [ ] RomM sign-in, downloads and save sync as above.
- [ ] Play hands the game to the emulator app (Azahar, Flycast…) and the emulator opens the right file. Returning clears the playing indicator. After closing the emulator, sync saves from Saves.
- [ ] "Download" on an update opens Android's installer.
- [ ] Save bridge: install melonDS or Dusklight from the Store, save in a game, come back: the save shows in the game's info and on RomM. Updating the app keeps its saves.
- [ ] Wind Waker HD Recomp: the first Play says where the game is, and picking it in the app builds the port. Save on a computer, close the game, press Play on the handheld: the same save is there. Then the other way round.
- [ ] With an official copy of an emulator installed, Play still works; installing a version from its page asks to uninstall it first. Keeping it changes nothing; uninstalling carries on with the install.
- [ ] Updating from a 0.1.2 beta with games played in the app container: each game's info lists the old save under its backups, and Settings › Library shows "Old app container" until it is cleared.

Verify both a quick return and a regular session. The return signal leaves the external process
state unconfirmed. Close the external game and use Saves to sync files Romora can access.

### RetroAchievements

- [ ] Settings › Achievements: sign in with user name and web API key; a wrong key says so.
- [ ] Play a game in DuckStation, PCSX2 and PPSSPP (Windows): the emulator is already signed in, and an unlock shows in the game's info afterwards.
- [ ] A disc game and a cartridge game both find their achievement set.

### Search with a controller and on Android

- [ ] Open search with the controller's View / Create / − button: the on-screen keyboard types, Y / △ / X deletes, Start jumps to results.
- [ ] On Android, search shows the soft keyboard when opened by touch.

### GitHub (votes, favourites, settings sync)

- [ ] Settings › GitHub › Sign in: the code shows, Open GitHub opens the device page, entering the code signs in.
- [ ] 👍/👎 on a way to play shows up as a reaction on the game's Discussion; the hourly Scores run changes the score.
- [ ] Favourites and settings made while signed out are kept after signing in (merged, newest wins).
- [ ] Settings sync: change the theme on device A, start device B, it follows. With a passphrase, B asks for it.
- [ ] Signing out keeps everything working locally.
