<p align="center"><img src="docs/brand/banner.svg" alt="Romora" width="100%"></p>

<p align="center">
  <a href="https://github.com/ensapra/romora/releases/latest"><b>Download</b></a> ·
  <a href="https://github.com/ensapra/romora/actions/workflows/ci.yml"><img src="https://github.com/ensapra/romora/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

# Romora

Romora is a lightweight, controller-first game launcher for **Windows, Linux and Android**
(macOS in progress).
Search your games, PC ports (recomps and decomp ports) and emulators, pick one, and Romora sets everything up and
drops you back where you left off.

> Status: early development. Expect rough edges and breaking changes between releases.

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

The full list, with how each one is tested, is in [docs/FEATURES.md](docs/FEATURES.md); what's
planned is in [docs/ROADMAP.md](docs/ROADMAP.md).

- **One search** across your games, ports and emulators (Ctrl+K, or the on-screen keyboard with
  a controller).
- **Pick and play.** Every way to play a game is listed and ranked. Romora downloads the ROM,
  installs the port or emulator, fetches the BIOS, writes sensible settings (folders,
  controller, no first-run wizards) and launches the game.
- **Your library, two ways.** ROMs come from a [RomM](https://github.com/rommapp/romm) server
  (downloaded on demand, playable offline afterwards) or from a local folder laid out the way
  RomM, Batocera or ES-DE lay out a library. Romora only reads that folder.
- **Save sync.** Game saves sync both ways with RomM before a game starts and after it closes,
  with backups of anything replaced. Conflicts follow a policy you choose (default: newest).
- **Ports and emulators from GitHub.** About 70 PC ports (recomps and decomp ports) and 30
  emulators, installed and updated from their GitHub releases. The Store groups ports by game,
  with their own pictures, and emulators by console. Anyone can add one with a small TOML file.
- **Safe downloads.** One resumable download queue for games, ports and emulators. Every port
  and emulator is checked on [VirusTotal](docs/virustotal.md) by its SHA-256 before it
  downloads, with the result shown in the Store, and its checksum is verified before install.
- **Game window setting:** fullscreen, borderless or windowed, for emulators and ports.
- **RetroAchievements:** progress in each game's info panel and a note when you unlock one.
- **Community scores.** Vote 👍 or 👎 on how well a port or emulator plays a game, and star your
  favourites. Optional GitHub sign-in syncs preferences in a secret gist.
- **Controller first,** on every platform: spatial navigation, Xbox, PlayStation or Switch
  button glyphs. Keyboard and mouse work too. Dark and light themes.
- **Report a bug from Settings,** with a scrubbed log attached.
- **Updates** install themselves on Windows and Linux (signed, weekly releases).

## Tech stack

| Part | Choice | Why |
| --- | --- | --- |
| App shell | [Tauri 2](https://tauri.app) | One codebase for Windows, Linux and Android (macOS next); small installers, low memory use |
| Core | Rust (`src-tauri/`) | RomM API, downloads, save sync, GitHub releases, launching emulators |
| UI | Svelte 5 + TypeScript (`src/`) | Fast, small UI designed for TV and controller navigation |
| Catalog | TOML manifests (`catalog/`) | Recomps and emulators described as data, added by pull request |

## Repository layout

```
.github/workflows/  CI, releases, catalog checks, port discovery, score tallies and VirusTotal lookups
catalog/            Port and emulator manifests (one TOML file each): ports/, emulators/
docs/               Catalog format, design notes, feature checklist (FEATURES.md), roadmap to-do list (ROADMAP.md)
  brand/            Logo, icons and banner (SVG sources and PNG exports)
  screenshots/      README screenshots (made by `npm run screenshots`)
preview/            Web preview of the UI with sample data (`npm run build:preview`)
scripts/            Release, catalog, VirusTotal and screenshot helpers (Node)
src/                Svelte UI
  lib/              Components, state and the API layer (`api.ts`, mock in `mock.ts`)
  lib/tabs/         One component per tab
src-tauri/          Rust core and Tauri app shell
static/             Files served as-is (favicon)
```

## Adding a port or emulator

Add one TOML file to `catalog/ports/` or `catalog/emulators/` and open a pull request.
See [docs/catalog-format.md](docs/catalog-format.md) for the fields. If you'd rather not write
the file yourself, [open an issue](https://github.com/ensapra/romora/issues/new) with a link to
the project's releases.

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
the last release, the Release workflow builds Windows and Linux installers and an Android APK,
and publishes them as a GitHub release whose notes list the commits since the previous one.
The version is the previous release's patch number plus one. Only the newest 3 releases are
kept; older releases and their tags are deleted.

- To release right away, run the Release workflow by hand from the Actions tab (pick a minor or
  major bump there if needed).
- Installed copies of Romora on desktop see the new version on their next start and offer
  "Update and restart".

Update bundles are signed. The workflow needs two repository secrets:
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The matching public
key is in `src-tauri/tauri.conf.json`.

## License

MIT. See [LICENSE](LICENSE).
