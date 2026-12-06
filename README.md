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

- **One search** across your games, ports and emulators.
- **Pick and play.** Romora downloads the ROM, installs the best port or emulator, fetches the
  BIOS, applies sensible settings and launches the game.
- **Your library, two ways:** a [RomM](https://github.com/rommapp/romm) server, or a local
  folder in RomM's layout (only ever read).
- **Save sync** with RomM, both ways, with backups.
- **~70 PC ports and 30 emulators** installed and updated from GitHub, each checked on
  [VirusTotal](docs/virustotal.md) before it downloads. New ports are found automatically, with
  [RecompHaven](https://recomphaven.com)'s help.
- **Controller first** on every platform, with achievements and community scores built in.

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
  local folder in RomM's layout. Batocera, RetroBat and ES-DE console folder names work too.
- **Emulators:** about 30, from the Atari 2600 to the PS3 and Xbox 360. On Android,
  Romora installs and starts the Android builds of emulators (such as Azahar, melonDS, Flycast,
  Vita3K and ARMSX2).
- **PC ports:** about 70 recomps and decomp ports, on computers only. Not every port or emulator
  has a build for every platform.

## Tech stack

| Part | Choice | Why |
| --- | --- | --- |
| App shell | [Tauri 2](https://tauri.app) | One codebase for Windows, macOS, Linux and Android; small installers, low memory use |
| Core | Rust (`src-tauri/`) | RomM API, downloads, save sync, GitHub releases, launching emulators |
| UI | Svelte 5 + TypeScript (`src/`) | Fast, small UI designed for TV and controller navigation |
| Catalog | TOML manifests (`catalog/`) | Recomps and emulators described as data, added by pull request |

## Repository layout

```
.github/workflows/  CI, releases, catalog checks, port discovery, score tallies and VirusTotal lookups
catalog/            Port and emulator manifests (one TOML file each): ports/, emulators/
docs/               Catalog format, release steps (RELEASING.md), design notes, feature checklist (FEATURES.md), roadmap to-do list (ROADMAP.md)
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

## License

MIT. See [LICENSE](LICENSE).
