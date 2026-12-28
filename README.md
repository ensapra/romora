<p align="center"><img src="docs/brand/banner.svg" alt="Romora" width="100%"></p>

<p align="center">
  <a href="https://github.com/ensapra/romora/releases/latest"><b>Download</b></a> ·
  <a href="https://github.com/ensapra/romora/actions/workflows/ci.yml"><img src="https://github.com/ensapra/romora/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

<div align="center">

  <!-- Website -->
  <a href="https://ensapra.com">
    <img src="https://img.shields.io/badge/Website-Visit-1999?style=for-the-badge&logo=googlechrome&logoColor=white" alt="Ensapra Website" />
  </a>

  <!-- Discord -->
  <a href="https://ensapra.com/links/discord">
    <img src="https://img.shields.io/badge/Discord-Join_Server-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join Ensapra Discord" />
  </a>

  <!-- Patreon -->
  <a href="https://ensapra.com/links/patreon">
    <img src="https://img.shields.io/badge/Patreon-Support-FF424D?style=for-the-badge&logo=patreon&logoColor=white" alt="Support Ensapra on Patreon" />
  </a>
</div>

# Romora

Romora is a lightweight, controller-first game launcher for **Windows, macOS, Linux and Android**.
Search your games, PC ports (recomps and decomp ports) and emulators, pick one, and Romora sets everything up and
drops you back where you left off.

> Status: early development. Expect rough edges and breaking changes between releases.
> **macOS support is very experimental**: unsigned, not notarized, with little testing on real Macs.
> Romora is built largely with AI assistance; see the [disclaimer](#disclaimer).

<p align="center">
  <a href="docs/showcase/romora.mp4"><img src="docs/showcase/romora.webp" alt="Romora in 33 seconds: your games come in, one is set up and played, its save moves to a handheld, then the Store and every device" width="100%"></a>
  <br><sub><a href="docs/showcase/romora.mp4">Watch it with sound</a>. Sample library; setup is sped up, and the game was recorded on a PC.</sub>
</p>

<p align="center">
  <img src="docs/screenshots/home.webp" alt="Home: the games you played last, over the selected game's wallpaper" width="100%">
</p>

<p align="center">
  <img src="docs/screenshots/store.webp" alt="Store: a banner of new and trending ports, ports for the games you have, and emulators" width="100%">
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/game.webp" alt="Game info: ways to play, saves, play time and pictures"></td>
    <td width="50%"><img src="docs/screenshots/port.webp" alt="Port details: versions, what Romora does with it, and sources"></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/library.webp" alt="Library: every game with its box art, last played first"></td>
    <td><img src="docs/screenshots/downloads.webp" alt="Downloads: one queue for games, ports, emulators and save transfers"></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/settings.webp" alt="Settings: where ports and emulators come from and which Store sections show"></td>
    <td><img src="docs/screenshots/search.webp" alt="One search across games, ports and emulators (Ctrl+K)"></td>
  </tr>
</table>

<table>
  <tr>
    <td width="60%"><img src="docs/screenshots/handheld.webp" alt="Home on an Android handheld, with the controller's buttons along the bottom"></td>
    <td width="40%"><img src="docs/screenshots/two-screens.webp" alt="A handheld with two screens: the selected game's art above, Romora below"></td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/phone-store.webp" alt="Romora on a phone: Store" width="30%">
  &nbsp;
  <img src="docs/screenshots/phone-library.webp" alt="Romora on a phone: Library" width="30%">
  &nbsp;
  <img src="docs/screenshots/phone-game.webp" alt="Romora on a phone: game info" width="30%">
</p>

<sub>Screenshots use the web preview's sample library: real games, with box art, banners and wallpapers fetched when the pictures are taken, not shipped. Romora has no games: you bring your own. The upper screen of the two-screen handheld is drawn by Android, so its picture is laid out from what Romora sends it. Regenerate them with `npm run screenshots`.</sub>

## Features

See [the platform acceptance matrix](docs/PLATFORM-ACCEPTANCE.md) for the cross-platform
capability contract and the distinction between automated evidence and real-device checks.

- **One search** across your games, ports and emulators.
- **Pick and play.** Romora downloads the ROM, installs the best port or emulator, fetches the
  BIOS, applies sensible settings and launches the game. Ports that ship a
  [`recomplauncher.json`](docs/recomplauncher-support.md) profile get their setup (game files,
  extraction, first build) and saves handled the same way. Ports open their own
  launcher first, unless you turn on "Skip to game" for that game.
- **[Handoff](https://github.com/ensapra/handoff-spec) support.** Games and emulators that ship a
  `handoff.json` are started, given their files and BIOS, and have their saves synced with RomM
  through their own commands, on desktop and Android ([details](docs/handoff-support.md)).
- **Two screens.** On handhelds such as the AYN Thor, the bottom screen has Romora and the top one
  shows the art of the game you're on; games open on the top screen. Swap them or use one screen in
  Settings › Appearance.
- **Game shortcuts for other front ends.** Windows shortcuts, Linux desktop entries and Android
  shortcut files, one folder per console, so iiSU, ES-DE, Daijishō or Playnite start games
  through Romora and saves still sync ([setup](docs/shortcuts.md)). On computers a shortcut opens
  only a small window that follows the game and syncs its saves, never the full app.
- **Your library, from several sources:** [RomM](https://github.com/rommapp/romm) servers and
  local folders in RomM's layout (only ever read), side by side. Games come in only through
  sources; on Android, folders come from the system folder picker. The Library opens on a folder
  per console (its games, then its ports, then its emulators), or groups by type, state, A–Z or last played.
  When two sources have the same game, the one first in your order wins.
  **Allow deleting local files** (Settings › Library; on with RomM, off without) guards your
  games and saves: when off, removing a game only removes its port, or its emulator if no
  other game uses it.
- **Artwork** from next to your games, RomM, libretro-thumbnails or Wikipedia (both on by
  default, so games have covers without RomM, new releases too), in the order you choose. Every picture is kept in the
  app's cache folder, which Settings › Library empties.
- **Save sync** with RomM, both ways, on every platform including Android. You always have the final word: when RomM can't be reached,
  both copies changed, or a save is gone from RomM, Romora asks before the game starts. Saves are never overwritten: a replaced copy becomes a backup (the newest 10 kept), per save
  format. One save per game across emulators: Romora shows whether your save works with each way
  to play and converts it where the format is known. A game's info shows every copy and backup;
  each transfer shows in Downloads with Retry; games you only have a save for show as "Save only".
  Import a save from another device or emulator in the game's info, a ZIP or a loose file of any
  type (the old one is backed up). Saves uploaded to RomM by hand work the same way.
  Saves and backups always stay in the selected local saves folder. Signing in to the single shared
  RomM connection also enables automatic save uploads. On RomM 5.5 or newer, the game's info lists
  channels with their save histories; create or select a channel there before playing, and subsequent
  saves upload to that channel. Switching keeps local backups and restores the previous channel if
  its replacement cannot download. A channel holds one save: for a port that is its save ZIP, and
  raw files beside it stay ordinary RomM saves. Games with several save files and no such ZIP keep
  plain save sync on the implicit default and never upload to a different channel silently.
- **Already installed a port or emulator yourself?** "Use your copy" in its info points Romora at
  your folder: Play starts it there and its saves sync, without moving or changing anything.
- **Downloads** run as many at once as you choose, under an optional speed limit, and ports and
  emulators can update themselves.
- **Ports and emulators from Addons:** Quiver, RecompLauncher, Scoop Emulators (Windows) and
  the Obtainium Emulation Pack (Android) are built in (plus a small Romora list of emulators no
  source has yet), kept fresh on their own, merged into one Store by repository, with each source's rating
  and what Romora can do with it shown plainly. Addons update themselves from this repository, with
  no app update needed. Recomps, decomps and other native ports are all just a **Port**. Keep several
  versions side by side, opt in to pre-releases, and hide ports and emulators their source says were
  made with AI. Emulators published on their own download page or Forgejo server (Eden, Dolphin,
  PPSSPP) install too, and store-only apps (Pizza Boy) open their store page, then play like any
  other once installed. Every Addon, the defaults included, is its own folder you can switch off,
  remove, or add back by address or from a file; anyone can [build an Addon](docs/addons.md).
  Downloads are checked against their published SHA-256. On Android, emulators download
  in Romora too and install through Android's own install screen. Saves sync with RomM from
  RetroArch (most consoles, DS and PSP included), PPSSPP, Azahar and Dolphin (Wii), and ways to play whose saves
  sync are offered first.
- **A Store to browse them:** a New and trending banner, a For you row built from the games
  you have, the most useful emulators, and a folder per console. Its sections can be hidden and
  reordered in Settings. It only lists what your device can run, fully supported ports and
  emulators first.
- **Downloads like a game launcher:** live speed graph and time left, then the queue and what
  finished, resuming after you close Romora.
- **One info window** for games, ports and emulators, over a blurred banner wallpaper, with a
  slideshow of pictures (RomM screenshots, in-game shots, the project's own README pictures).
- **Settings in one place:** a page per section, RomM in its own section, the order of sources
  per kind (ports, emulators, games, BIOS, covers), and favourites and settings synced through an
  optional GitHub sign-in, including emulators' and ports' own graphics, enhancement and
  control settings, so a new device plays the way you set things up.
- **Android, ready to play:** the must-work emulators (RetroArch, Dolphin, Eden, PPSSPP, Azahar,
  melonDS, Vita3K, ARMSX2 and more) and ports such as Dusklight and Wind Waker HD Recomp
  install and start from Romora, each with its Windows and Linux counterparts. Romora asks for
  Android permissions only when a step needs them, and syncs saves when you leave a game. Romora adds a small
  save bridge to the emulators and ports it installs, so even saves in their private folders
  sync ([how Android works](#how-romora-works-on-android)).
- **Controller first** on every platform, with achievements built in.

Everything else, and how it's tested, is in [docs/FEATURES.md](docs/FEATURES.md); plans are in
[docs/ROADMAP.md](docs/ROADMAP.md).

## Compatibility

| Platform | Status | Download |
| --- | --- | --- |
| Windows 10 and 11 (x64) | Supported | `.exe` installer, updates itself |
| Linux (x64) | Supported | `.AppImage`, updates itself |
| Android (arm64 phones, tablets and handhelds) | Supported | `.apk`, updates from inside the app |
| macOS (Apple silicon and Intel) | Very experimental | `.dmg`, not notarized: the first start needs System Settings > Privacy & Security > Open Anyway |
| iOS | Not yet | |

- **Games:** a [RomM](https://github.com/rommapp/romm) server (tested against RomM 5.4) or a
  local folder in RomM's layout or any other: games are found in sub-folders at any depth, console
  folders can be named loosely (`gba`, `romm_gba`, `Game Boy Advance ROMs`), and loose ROMs are
  placed by file type.
- **Emulators:** whatever your Addons list, from the Atari 2600 to the PS3 and Xbox 360. On
  Android, Romora installs and starts the Android builds of emulators (such as RetroArch,
  Azahar, melonDS and Vita3K).
- **PC ports:** recomps and decomp ports from your Addons, on computers only. Not every port or
  emulator has a build for every platform.

## How Romora works on Android

On Android, Romora doesn't run games itself. It installs emulators and ports as normal Android apps,
hands each game to the right app, and syncs that app's saves with RomM when you're done. In order:

1. **Install Romora.** Download the `.apk` from [Releases](https://github.com/ensapra/romora/releases/latest)
   and allow **Install unknown apps** for your browser or file manager. Romora isn't on Google
   Play. Later versions download inside Romora (signature and SHA-256 checked) and install through
   Android's own install screen.
2. **First start.** The welcome asks for your RomM server (or none), then your games and saves
   folders. A local games folder is picked with Android's folder picker, and Romora can only see
   the folders you pick. **All files access** is asked once, for a shared `Romora` folder that apps
   such as RetroArch open by path. Other permissions are asked only when a step needs them
   ([full list](docs/PERMISSIONS.md#android-permissions)).
3. **Getting a game ready.** Games from RomM download into Romora's folder. Games from a picked
   folder are copied in before they start. Romora's folders show under "Romora" in Android's Files
   app, so you can manage the files there.
4. **Installing an emulator or port.** The Store lists only apps with an Android build for your
   device (from the Obtainium Emulation Pack and your other Addons). The APK goes through Downloads, is checked
   against its SHA-256, and then Android's install screen opens. You confirm every install.
5. **The save bridge.** Android keeps each app's own folders private, so Romora adds a small save
   provider to every app it installs and re-signs that app with a key kept only on this device. Only
   your Romora can use it, and it adds no permission to the app. This is how saves in an app's
   private folders sync. It needs Android 8 or newer, and you can turn it off in Settings › Store ›
   **Sync saves of Android apps** ([how it works](docs/android-patching.md)).
6. **Apps you installed elsewhere.** Android only updates an app with one signed by the same key.
   So a copy from a store or the project's own page has to be uninstalled before Romora installs its
   own. Romora tells you before downloading anything, backs up the saves it can reach, and opens
   Android's uninstall screen. Nothing is uninstalled without your confirmation. Until you do it,
   Play still works with your copy, but saves in its private folders don't sync.
7. **Play.** Romora checks for an update to the app, puts the save in place (asking first if RomM
   and the device disagree), then starts the app with the game. The ROM is shared as a
   `content://` link to that one file, so games can stay in Romora's folders. Apps that ship a
   [Handoff](docs/handoff-support.md) file get their files and saves through their own commands.
8. **After play.** A "Playing …" notification keeps Romora running while the game is open. With
   **Usage access** allowed, Romora sees the game close and syncs its saves straight away.
   Without it, saves sync once you're back in Romora and the files stop changing. If Android
   closed Romora during play, the sync happens on the next start or before the next Play. The copy
   that gets replaced is always kept as a backup.
9. **Other front ends.** iiSU, ES-DE and Daijishō can start games through Romora with `.romora`
   shortcut files, so saves still sync ([setup](docs/shortcuts.md)).

Things to know:

- **Keep Romora installed.** The keys for patched apps live in Android Keystore. Uninstalling
  Romora or clearing its data loses them, and the apps then need a save backup and a fresh
  install. Another phone gets its own keys.
- **Apps that check their own signature** may refuse to run after patching. Romora never changes
  those checks.
- Android keeps one version of each app (no side-by-side versions), and PC ports only run on
  Android when they have an Android build (Dusklight, Wind Waker HD Recomp, Peanuts Native,
  Banana Native).
- **Coming from the 0.1.2 betas?** Their app container (WhiteBox) is gone. Install your apps
  again from the Store. On first start Romora copies each game's container save to its backups,
  and the old folders stay until you clear **Old app container** in Settings › Library.

## Tech stack

| Part | Choice | Why |
| --- | --- | --- |
| App shell | [Tauri 2](https://tauri.app) | One codebase for Windows, macOS, Linux and Android; small installers, low memory use |
| Core | Rust (`src-tauri/`) | RomM API, downloads, save sync, GitHub releases, launching emulators |
| UI | Svelte 5 + TypeScript (`src/`) | Fast, small UI designed for TV and controller navigation |
| Addons | JSON manifests + sandboxed [Rhai](https://rhai.rs) scripts (`addons/`) | Each source of ports and emulators is a separate package, added or updated without rebuilding the app |

## Repository layout

```
.github/workflows/  CI, releases and Addon live checks
addons/             Addons (one folder each; all listed in Settings › Addons) and their schema
docs/               Addon guide, release steps (RELEASING.md), design notes, feature checklist (FEATURES.md), roadmap to-do list (ROADMAP.md)
  brand/            Logo, icons and banner (SVG sources and PNG exports)
  screenshots/      README screenshots (made by `npm run screenshots`)
preview/            Web preview of the UI with sample data (`npm run build:preview`)
scripts/            Release, Addon hashes and screenshot helpers (Node)
src/                Svelte UI
  lib/ui/           Shared building blocks with no app data (toggles, rows, hint bar, skeletons)
  lib/components/   One shared component per kind (game card, app tile, rows, folder tiles, art)
  lib/features/     Screens, one folder each (shell, store, library, play, downloads, info, settings, welcome)
  lib/state/        App state ($state stores: prefs, catalog, updater…)
  lib/input/        Controller and keyboard: moving, focus, button hints
  lib/api/          Backend API (`api.ts`) and the preview's mock backend (`mock/`)
  lib/utils/        Pure helpers (search, saves, ordering, consoles…), unit tested
  lib/platform/     Platform services (window, pickers, lifecycle)
src-tauri/          Rust core and Tauri app shell
static/             Files served as-is (favicon)
```

## Adding a port or emulator

Romora lists what its Addons list, so a port added to Quiver or RecompLauncher, or an emulator
added to Scoop Emulators or the Obtainium Emulation Pack, shows up in Romora by itself. To add a whole new source, [build an Addon](docs/addons.md). Emulator launch
details come from ES-DE, read live, and BIOS checksums from retrobios' metadata (130 consoles); what no
source has (emulator settings, where a port keeps its saves) is in Romora's own
[Romora](addons/romora/entries.json) Addon ([fields](docs/addon-entries.md)).

## Building from source

Prerequisites: [Node.js](https://nodejs.org) 20+, [Rust](https://rustup.rs) and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS
(plus the Android SDK and NDK for Android builds).

```sh
npm install
npm run tauri dev            # desktop, with hot reload
npm run tauri android init   # once, to generate the Android project
npm run tauri android dev    # Android device or emulator
npm run tauri build          # release build for the current OS
```

For frontend changes, see the [shared UI guide](docs/ui.md) for theme tokens, controls and reuse examples.

## Disclaimer

- **Built with AI.** Romora is developed largely with AI assistance: most of its code, tests and
  docs are written by Anthropic's Claude under the maintainer's direction, then tested and
  released by the maintainer. It can still have bugs that tests miss.
- **No warranty.** Romora is provided as is, under the MIT License. Use it at your own risk and
  keep backups of saves you care about.
- **No games included.** Romora does not provide ROMs, BIOS or firmware files, or any game data.
  It only uses files you supply, and you are responsible for having the right to use them.
- **Third-party software.** Ports and emulators come from their own projects' official releases,
  under their own licenses. Romora is not affiliated with them or with any console maker.

Full text: [docs/DISCLAIMER.md](docs/DISCLAIMER.md).

## Permissions and privacy

No telemetry, analytics, ads or accounts of its own. Romora only connects to GitHub and the other
sources its Addons read and the download sites they list, your RomM server, libretro-thumbnails (unless you switch its Addon off) and, if you sign
in, RetroAchievements and the Romora GitHub App (favourites and settings sync in a secret
gist; never passwords, tokens or folder paths). Sign-ins stay on your device, in the system
credential store where there is one.

On Android, Romora asks for **Install unknown apps** (to install emulators and its own updates;
you confirm each one) and **All files access** (a shared games and saves folder that emulators
like RetroArch can open), and can see which apps are installed so it can find your emulators.
The emulators and ports it installs carry a save bridge only Romora can use, and are signed with
a key made on your device; Settings > Store switches that off.
Desktop builds need no special permissions.

Every permission, connection and stored sign-in is listed in
[docs/PERMISSIONS.md](docs/PERMISSIONS.md).

## License

MIT. See [LICENSE](LICENSE).
