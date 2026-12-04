<p align="center"><img src="docs/brand/banner.svg" alt="Romora" width="100%"></p>

<p align="center">
  <a href="https://github.com/ensapra/romora/releases/latest"><b>Download</b></a> ·
  <a href="https://github.com/ensapra/romora/actions/workflows/ci.yml"><img src="https://github.com/ensapra/romora/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

# Romora

Romora is a lightweight, controller-first game launcher for **Windows, Linux and Android**.
Search your games, PC ports (recomps and decomp ports) and emulators, pick one, and Romora sets everything up and
drops you back where you left off.

> Status: early development. Nothing is playable yet.

## What it will do

- **One search** across your games, ports and emulators.
- **Pick and play.** Romora downloads the ROM, installs the right emulator or port,
  applies sensible defaults for your device and launches the game.
- **Your library, two ways.** ROMs come from a [RomM](https://github.com/rommapp/romm) server
  (downloaded automatically) or from a local folder laid out the way RomM lays out its library
  (`roms/<console>/<game>`). Romora only reads that folder.
- **Save sync.** Game saves sync both ways with RomM when you exit a game. Conflicts follow a
  policy you choose (default: keep the newest).
- **Artwork** comes from RomM. For a local folder, pictures next to your games are used, and
  box art from libretro-thumbnails can be turned on.
- **Controller support** out of the box, on every platform.
- **Recomps and emulators from GitHub.** Downloaded, installed and updated from their GitHub
  releases. Anyone can add a new one with a small manifest file (see below).

## Tech stack

| Part | Choice | Why |
| --- | --- | --- |
| App shell | [Tauri 2](https://tauri.app) | One codebase for Windows, Linux and Android; small installers, low memory use |
| Core | Rust (`src-tauri/`) | RomM API, downloads, save sync, GitHub releases, launching emulators |
| UI | Svelte 5 + TypeScript (`src/`) | Fast, small UI designed for TV and controller navigation |
| Catalog | TOML manifests (`catalog/`) | Recomps and emulators described as data, added by pull request |

## Repository layout

```
catalog/        Recomp and emulator manifests (one file each)
  emulators/
  ports/
docs/           Design notes and the catalog format
src/            Svelte UI
src-tauri/      Rust core and Tauri app shell
```

## Adding a port or emulator

Add one TOML file to `catalog/ports/` or `catalog/emulators/` and open a pull request.
See [docs/catalog-format.md](docs/catalog-format.md) for the fields. If you'd rather not write
the file yourself, open an issue with the "New recomp" template.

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

Releases are automatic. Every push to `main` that changes the app builds Windows and Linux
installers and an Android APK, and publishes them as a GitHub release whose notes list the
commits since the previous one. The version is the previous release's patch number plus one.

- Put `[skip release]` in a commit message to push without releasing.
- For a minor or major bump, run the Release workflow by hand from the Actions tab and pick it.
- Installed copies of Romora on desktop see the new version on their next start and offer
  "Update and restart".

Update bundles are signed. The workflow needs two repository secrets:
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The matching public
key is in `src-tauri/tauri.conf.json`.

## License

MIT. See [LICENSE](LICENSE).
