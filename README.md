<p align="center"><img src="docs/brand/banner.svg" alt="Romora" width="100%"></p>

<p align="center">
  <a href="https://github.com/ensapra/romora/releases/latest"><b>Download</b></a> ·
  <a href="https://github.com/ensapra/romora/actions/workflows/ci.yml"><img src="https://github.com/ensapra/romora/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

# Romora

Romora is a lightweight, controller-first game launcher for **Windows, macOS, Linux and Android**.
Search your games, PC ports (recomps and decomp ports) and emulators, pick one, and Romora sets everything up and
drops you back where you left off.

> Status: early development. Expect rough edges and breaking changes between releases.
> **macOS support is very experimental**: unsigned, not notarized, with little testing on real Macs.
> Romora is built largely with AI assistance; see the [disclaimer](#disclaimer).

<p align="center">
  <img src="docs/screenshots/library.webp" alt="Library: games ready to play, storage use and installed emulators" width="100%">
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/game.webp" alt="Game details with play time, achievements and ways to play"></td>
    <td width="50%"><img src="docs/screenshots/store.webp" alt="Store with PC ports and emulators grouped by console"></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/search.webp" alt="One search across games, ports and emulators (Ctrl+K)"></td>
    <td><img src="docs/screenshots/welcome.webp" alt="First-run setup: RomM server or a folder on this device"></td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/phone-home.webp" alt="Romora on a phone: home" width="32%">
  &nbsp;
  <img src="docs/screenshots/phone-library.webp" alt="Romora on a phone: library" width="32%">
</p>

<sub>Screenshots use the web preview's sample library: real games, with box art linked from libretro-thumbnails at run time (as Romora looks it up), not shipped. Regenerate them with `npm run screenshots`.</sub>

## Features

See [the platform acceptance matrix](docs/PLATFORM-ACCEPTANCE.md) for the cross-platform
capability contract and the distinction between automated evidence and real-device checks.

- **One search** across your games, ports and emulators.
- **Pick and play.** Romora downloads the ROM, installs the best port or emulator, fetches the
  BIOS, applies sensible settings and launches the game. Ports that ship a
  [`recomplauncher.json`](docs/recomplauncher-support.md) profile get their setup (game files,
  extraction, first build) and saves handled the same way.
- **Your library, from several sources:** [RomM](https://github.com/rommapp/romm) servers and
  local folders in RomM's layout (only ever read), side by side. Games come in only through
  sources; on Android, folders come from the system folder picker. The Library opens on a folder
  per console (its games, then its ports, then its emulators), or groups by state, A–Z or last played.
- **Artwork** from next to your games, RomM or libretro-thumbnails, in the order you choose,
  plus custom covers.
- **Save sync** with RomM, both ways, with backups.
- **Ports and emulators from Addons:** Quiver, RecompLauncher and Retro Launcher are built in
  and kept fresh on their own, merged into one Store by repository, with each source's rating
  and what Romora can do with it shown plainly. Install from the source you prefer, keep several
  versions side by side, and opt in to pre-releases. Anyone can [build an Addon](docs/addons.md).
  Downloads are checked on [VirusTotal](docs/virustotal.md) first. On Android, emulators download
  in Romora too and install through Android's own install screen, and RetroArch's saves sync with
  RomM like on a computer.
- **A Store to browse them:** a New and trending banner, a For you row built from the games
  you have, and a folder per console. Its sections can be hidden and reordered in Settings.
- **Downloads like a game launcher:** live speed graph and time left, then the queue and what
  finished, resuming after you close Romora.
- **Controller first** on every platform, with achievements built in.

Everything else, and how it's tested, is in [docs/FEATURES.md](docs/FEATURES.md); plans are in
[docs/ROADMAP.md](docs/ROADMAP.md).

## Tech stack

| Part | Choice | Why |
| --- | --- | --- |
| App shell | [Tauri 2](https://tauri.app) | One codebase for Windows, macOS, Linux and Android; small installers, low memory use |
| Core | Rust (`src-tauri/`) | RomM API, downloads, save sync, GitHub releases, launching emulators |
| UI | Svelte 5 + TypeScript (`src/`) | Fast, small UI designed for TV and controller navigation |
| Addons | JSON manifests + sandboxed [Rhai](https://rhai.rs) scripts (`addons/`) | Each source of ports and emulators is a separate package, added or updated without rebuilding the app |

## Repository layout

```
.github/workflows/  CI, releases, Addon live checks and VirusTotal lookups
addons/             Built-in Addons (one folder each), the Addon directory and schema
docs/               Addon guide, design notes, feature checklist (FEATURES.md), roadmap to-do list (ROADMAP.md)
  brand/            Logo, icons and banner (SVG sources and PNG exports)
  screenshots/      README screenshots (made by `npm run screenshots`)
preview/            Web preview of the UI with sample data (`npm run build:preview`)
scripts/            Release, Addon hashes, VirusTotal and screenshot helpers (Node)
src/                Svelte UI
  lib/              Components, state and the API layer (`api.ts`, mock in `mock.ts`)
  lib/tabs/         One component per tab
src-tauri/          Rust core and Tauri app shell
static/             Files served as-is (favicon)
```

## Adding a port or emulator

Romora lists what its Addons list, so a port added to Quiver, RecompLauncher or Retro Launcher
shows up in Romora by itself. To add a whole new source, [build an Addon](docs/addons.md); to
teach Romora how to set up an emulator or where a port keeps its saves, add it to the
[Romora profiles](addons/romora-profiles/entries.json) Addon ([fields](docs/addon-entries.md)).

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

## Releasing

Releases are batched, not one per commit. Every Monday at 06:00 UTC, if the app changed since
the last release, the Release workflow builds Windows and Linux installers, a universal macOS app (Apple silicon and Intel) and an Android APK,
and publishes them as a GitHub release whose notes list the commits since the previous one.
macOS is very experimental: if its build fails, the release goes out without macOS files.
The version is the previous release's patch number plus one. Only the newest 3 releases are
kept; older releases and their tags are deleted.

- To release right away, run the Release workflow by hand from the Actions tab (pick a minor or
  major bump there if needed).
- Installed copies of Romora on desktop see the new version on their next start and offer
  "Update and restart". On Android, Romora downloads the new APK itself and opens Android's
  install screen.
- macOS builds are only ad-hoc signed, not notarized by Apple, so the first start needs
  System Settings > Privacy & Security > Open Anyway. Notarizing needs
  an Apple Developer account: add its certificate and notarization secrets
  (`APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`,
  `APPLE_PASSWORD`, `APPLE_TEAM_ID`) and pass them to the macOS build in `release.yml`.

Update bundles are signed. The workflow needs two repository secrets:
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The matching public
key is in `src-tauri/tauri.conf.json`.

Android APKs must all be signed with the same key, or Android refuses to install an update over
the app. The workflow reads it from `ANDROID_KEYSTORE_BASE64` (the keystore, base64) and
`ANDROID_KEYSTORE_PASSWORD` (key alias `romora`). Without them the APK gets a one-off debug key.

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
sources its Addons read and the download sites they list, your RomM server, libretro-thumbnails and, if you sign
in, RetroAchievements and the Romora GitHub App (favourites and settings sync in a secret
gist; never passwords, tokens or folder paths). Sign-ins stay on your device, in the system
credential store where there is one.

On Android, Romora asks for **Install unknown apps** (to install emulators and its own updates;
you confirm each one) and **All files access** (a shared games and saves folder that emulators
like RetroArch can open), and can see which apps are installed so it can find your emulators.
Desktop builds need no special permissions.

Every permission, connection and stored sign-in is listed in
[docs/PERMISSIONS.md](docs/PERMISSIONS.md).

## License

MIT. See [LICENSE](LICENSE).
