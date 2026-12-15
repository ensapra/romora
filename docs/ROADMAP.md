# Romora roadmap

A to-do list of everything planned for Romora. Tick a box (on GitHub: edit the file, change `[ ]` to `[x]`) when an item is done. How each finished feature works and is tested lives in [FEATURES.md](FEATURES.md).

## Next up

Asked for, not started yet.

- [ ] RomM as an Addon, through an Addon SDK (for now it has its own Settings section)
- [ ] Open the app straight on the Home page
- [ ] Customisable Home: pick and order its sections, such as Ready to play, Recently played, Favourites, Recently added
- [x] Check recomps and emulators with VirusTotal before installing them, and show the result in the Store
- [ ] Clearer download UI while unpacking, so it's obvious a game isn't stuck (progress or activity, file count, elapsed time)
- [ ] Ship of Harkinian, 2 Ship 2 Harkinian and similar ports set up their ROM automatically on macOS and Linux, with no manual ROM picking on first start (goal: zero manual configuration)
- [x] Game shortcuts: on Android, shortcuts for frontends (ES-DE, Daijisho, Beacon) that launch the game through Romora; on Windows, normal desktop or Start menu shortcuts that launch a game
- [x] Fetch recomps from [recomphaven.com](https://recomphaven.com) as an extra catalog source (new ports, updates and quality tiers)
- [x] ~~Load the catalog remotely~~ (replaced by Addons), so new and updated ports and emulators reach players without an app update: CI signs the checked catalog and publishes it to the `catalog-data` branch; the app fetches it on launch, verifies and caches it, and falls back to the built-in copy. Settings > Store: update now + automatic toggle
- [ ] ROM sources as plugins: RomM, local folder, WebDAV, Google Drive, and a user-defined source (several RomM servers and folders at once is done; WebDAV, Google Drive and user-defined are not)
- [ ] Android handhelds: the on-screen keyboard covers the text field being typed in (seen on the Welcome screen). Scroll the focused field above the keyboard, or resize the page for it
- [ ] Android layout: keep the top bars stuck to the top, and hide the system notification bar while Romora is open (immersive mode)
- [ ] Bug (Android): after the ROM downloads, the game stays red at 0% with no info (maybe the emulator is downloading). Show what is downloading or being set up, with progress, and find out why it sticks at 0%
- [x] Search results show the game's cover art (and the port's or emulator's picture) instead of the letter placeholder icon
- [ ] Settings › Storage: clear downloaded ROMs, emulators, recomps, artwork cache, game info cache and logs, each with its size and a confirm step

## In progress

Open pull requests.

- None right now.

## Waiting on Pau

Decisions and account steps only Pau can do.

- [x] Name: keeping "Romora" for now
- [x] Android release signing: keystore made (project files, android-signing/)
- [x] Android release signing: add the 2 repo secrets `ANDROID_KEYSTORE_BASE64` and `ANDROID_KEYSTORE_PASSWORD`, keep a private backup of the keystore
- [ ] macOS notarization with an Apple Developer account
- [x] Updater signing key: `%USERPROFILE%\.tauri` backed up
- [x] VirusTotal: add the repo secret `VIRUSTOTAL_API_KEY` (free key from virustotal.com) so the daily check runs
- [x] Updater signing key: repo secrets confirmed set
- [x] Check that GitHub starring works
- [x] Add "UI tests" back as a required check in the branch ruleset
- [x] Allow auto-merge in the repository settings
- [ ] GitHub App: Issues read and write, for in-app bug reports
- [ ] GitHub sign-in: `ROMORA_GITHUB_CLIENT_ID` repo variable (for favourites and settings sync)
- [x] Library by console: sticky console bar, a chip glides to its section, the bar follows the scroll
- [x] Library console folders (games, ports, emulators) and a "Group by" setting: console, none, state, A–Z, last played

## Partly done

Built, but needs finishing or a check on real hardware ([TESTING.md](TESTING.md)).

- [ ] Play: check each emulator and port on real hardware
- [ ] Play on Android: intents to emulator apps, checked on a device
- [ ] Emulator save folders bridged for more emulators than mGBA, melonDS and Snes9x
- [ ] Emulator auto-setup for more emulators than DuckStation, PCSX2, mGBA, PPSSPP and xemu
- [ ] ares Game Boy Advance BIOS, checked on real hardware
- [ ] Game window setting (fullscreen, borderless, windowed) for the remaining emulators and ports
- [ ] RetroAchievements sign-in for more emulators than DuckStation, PCSX2 and PPSSPP
- [ ] Preferred recomps vs emulators: toggle in Settings (ranking is done)
- [x] Android update downloads and opens the installer inside Romora
- [ ] Android update installs over the current app, checked on a device across two signed releases
- [ ] Android portrait and landscape, back gesture and controller, checked on a device
- [ ] Desktop auto update checked end to end across two versions

## Later

Planned, not started.

- [ ] Resume where you left off
- [ ] Android: pick the saves folder (games folders now come from the system folder picker, needs a device check)
- [ ] RetroAchievements hardcore mode setting and leaderboards
- [ ] Disc games matched to RetroAchievements by hash, not only title
- [ ] Report play time back to RomM
- [ ] iOS

## Done

- [x] Gear icon for Settings
- [x] macOS support: Apple silicon and Intel `.dmg` ([#33](https://github.com/ensapra/romora/pull/33)); very experimental, not notarized
- [x] Report a bug from Settings, with scrubbed logs ([#20](https://github.com/ensapra/romora/pull/20))
- [x] Downloads at the same time (1–8) and a speed limit, in Settings › Downloads
- [x] Settings rework: one page per section, RomM its own section, order per kind, Addons page ([#105](https://github.com/ensapra/romora/pull/105), [#114](https://github.com/ensapra/romora/pull/114))
- [x] Store lists only what this device can run; recomps and decomps are all just "Port" ([#109](https://github.com/ensapra/romora/pull/109))
- [x] Hide AI-generated ports and emulators (Settings › Store)
- [x] Game and port/emulator info share one window, with a blurred banner wallpaper ([#113](https://github.com/ensapra/romora/pull/113))
- [x] Ports with a `recomplauncher.json` profile: guided setup, extraction and checks, first build, launch and save archive ([details](recomplauncher-support.md), [play validation](play-validation.md))
- [x] Handoff (`handoff.json`) support: launch, file/BIOS import, save sync through the game's own commands, desktop and Android ([details](handoff-support.md))
- [ ] Handoff: check with a real game shipping `handoff.json`; `settings` export/import; language option
- [x] Several game sources at once (RomM servers and folders), added and removed in Settings › Library
- [x] ~~Add ROMs~~ removed from the UI (2026-12-06): games come in only through sources. Rust `imports` backend still to remove
- [x] Android games folders through the system folder picker (needs a device check)
- [x] Settings › Artwork: reorderable source list, online toggle, custom covers and refresh per game
- [x] Settings in Working and Experimental groups, Saves under Experimental

- [x] Android launcher icon uses the Romora logo (adaptive, with themed-icon monochrome layer)
- [x] Welcome in two steps: use RomM or not (address and sign-in), then local folders for games, saves, BIOS, emulators and ports
- [x] Android: choose the games and saves folders (any folder on the device's storage or SD card)
- [x] RomM sign-in, address check, token refresh
- [x] Local games folder in RomM's layout, multi-file games, tag-free names; folder only ever read
- [x] Changing a folder never deletes or replaces anything already there
- [x] Library from RomM, offline from the last list, artwork from RomM, next to the game or libretro-thumbnails
- [x] Choose the way to play before downloading; game and port or emulator download together
- [x] Play on desktop: launch the chosen port or emulator, play time and last played
- [x] Unpack zip, 7z and tar downloads
- [x] Layout: Play tab, Library, Saves, Store, Downloads, Settings as its own screen
- [x] Dark and light theme, own title bar, grid options, tab animation
- [x] Global search from any tab, with a controller keyboard
- [x] Download queue: resumable, multi-step, pause, cancel, retry, SHA-256 checked
- [x] Controller-first navigation, button layouts and glyphs, several controllers
- [x] Own catalog of ports (recomp, decomp, runtime) and emulators, live from GitHub Releases (replaced by Addons)
- [x] Addons replace the catalog: Quiver, RecompLauncher, Scoop Emulators and Obtainium Emulation Pack, plus setup Addons (Romora's own, ES-DE launch details, retrobios BIOS checksums) and picture Addons (libretro thumbnails, App icons), all shown and removable; merged by repository with source choice; Settings › Addons (enable, order, refresh, automatic updates with undo, remove, add by address, every repository Addon listed live); side-by-side versions and release channels; ratings from the sources instead of votes ([docs/addons.md](addons.md))
- [x] Port discovery pull request (runs when RecompHaven's feeds change, weekly at the latest)
- [x] Switch and Switch 2 ports from Awesome Switch Recomp in port discovery
- [x] Switch and Switch 2 emulators (Eden, Eglantine, Lichii), Forgejo releases as a source
- [x] Weekly emulator watch issue (Scoop emulators bucket, Obtainium Emulation Pack)
- [x] Emulators from download pages and Forgejo servers (Obtainium's HTML sources: Eden, Dolphin, DuckStation, PPSSPP, Play!, Citron Neo); store-only Android apps (Pizza Boy A) open their store page and are found once installed; apps joined across Addons by Android app id
- [x] Android ports: Peanuts Native and Banana Native (Switch/Switch 2 natively on Android), games kept in sync; discovery drafts Android builds
- [x] Store: ports by game with port art, consoles as tiles, install and remove
- [x] Install shown on the cover: red game, green port or emulator, blue setup, liquid fill
- [x] BIOS, firmware and keys from a folder or RomM, missing-BIOS dialog
- [x] Every way to play shown per game, ranked; favourites and votes without an account
- [x] Settings sync in a secret gist, optional passphrase
- [x] Emulator and port settings (graphics, enhancements, bindings) synced between devices, keys declared per Addon entry (`setup.sync`)
- [ ] Settings sync for Eden, RPCS3, Vita3K, Cemu (YAML/XML configs), Dusklight, Longshot, Wind Waker HD recomp
- [x] Emulator settings, portable mode and saves written before each game
- [x] RetroAchievements: sign-in, game matching, progress and unlocks
- [x] Two-way save sync with RomM, conflict policy, backups
- [x] Settings rework: one line per setting; RomM section; order per kind (ports, emulators, games, BIOS, covers); download limits and auto-update in the core; save transfers in Downloads; save-only games; Saves tab removed
- [x] Manual releases, one file per platform, update checks, desktop auto update
- [x] CI: Windows, Linux, Android build, UI tests, live RomM tests
- [x] Logo, README banner, UI preview page
- [x] Faster CI: skip Rust and Android work a PR doesn't need ([#35](https://github.com/ensapra/romora/pull/35))
- [x] Faster CI again: macOS check builds one architecture without LTO, no debug info in CI builds, front-end checks once instead of on every OS
- [x] Sign-in tokens in the system keychain, no silent http fallback ([#8](https://github.com/ensapra/romora/pull/8))
- [x] README screenshots and preview with real games and box art ([#30](https://github.com/ensapra/romora/pull/30))
- [x] Release 0.1.26 out with everything above
