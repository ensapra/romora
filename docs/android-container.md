# App container on Android

An alternative, off-by-default [experimental APK save bridge](android-patching.md) installs
patched apps directly into Android. Enabling it turns off the container; existing copies and
saves remain separate.

**Status:** on by default since 2026-12-16 (saves syncing is the point). Every Android build has it; the player can switch it off in Settings › Store › "Install Android apps inside Romora".

## Why

Most Android emulators keep their saves in their own private folder, and Romora can't open that folder. In the container build, Romora installs emulator and port APKs into its own app container instead of into Android. Apps there run as Romora:

- their private folders are inside Romora's storage
- what they see as shared storage (`/storage/emulated/0`) is redirected into Romora's own folder

So Romora reads and writes their saves directly. It needs no "All files access", no folder picker and no Shizuku.

## How it fits

| Piece | Where |
| --- | --- |
| Engine | [WhiteBox](https://github.com/ensapra/WhiteBox) (Apache-2.0), Romora's fork of [NewBlackbox](https://github.com/ALEX5402/NewBlackbox), pinned commit, built from source |
| Build wiring | `scripts/android-container.mjs`, run after `android-setup.mjs` by every Android build (CI, releases, the container tests) |
| Kotlin | `src-tauri/android-container/`: `RomoraApplication` starts the engine when the switch is on, `ContainerPlugin` installs, lists, starts and removes apps; `test/` holds the CI test hook (test builds only) |
| Rust | `src-tauri/src/platform/container.rs`; `applications.rs` sends installs and uninstalls there when it's on; the launcher starts container apps there; `shared_root_for` points `{shared}` and `{storage}` into the container |
| Setting | Settings › Store › "Install Android apps inside Romora" (Android only, on by default). The engine has to start before anything else in the app, so the switch is a file in Romora's folder (`app-container-off` when switched off) and Romora restarts when it changes |

With the switch off, none of the engine runs and Romora installs apps into Android as before. If the container refuses an app, Romora falls back to Android's installer.

## Choices made for safety

- WhiteBox removes NewBlackbox's crash log upload (it sent logcat and device details to a third-party server), its VPN service and the demo app.
- Romora also turns off the engine's daemon service (an always-on notification) and installs from inside the container.

## Known gaps and risks

- Every Android release can break the engine, because it hooks Android internals. Play Protect and antivirus apps may flag the build.
- NewBlackbox's manifest asks for 226 permissions. WhiteBox keeps the 13 that emulators and ports use (network, Bluetooth controllers, sound and microphone, staying awake, notifications, the engine's own service) and drops the rest: SMS, calls, contacts, calendar, location, accounts, launcher badges and hardware requirements. Romora's own permissions stay as they are. The engine's roughly 300 placeholder components remain, because apps inside run in them.
- The app keeps Romora's normal target SDK. (The first container builds targeted SDK 28, like the engine's demo.)
- Saves only sync for apps whose Addon gives an Android save path: `{shared}`, `{storage}`, `{app_files}` for the app's own `Android/data/<package>/files` folder, or `{app_data}` for its private `/data/data/<package>` folder. Inside the container, a path in the app's own folders wins over a shared one. The must-work apps and where their saves are:

| App | Android save path |
| --- | --- |
| Dusklight | `{app_data}/files/{disc_region}/Card A` (its SDL folder; region from the disc ID), same archive layout as on computers |
| Wind Waker HD | `{app_files}/save` |
| Eden | `{app_files}/nand/user/save/0000000000000000/*` |
| Peanuts Native, Banana Native | `{app_files}/saves/<title id>` |
| ARMSX2 (PS2) | `{app_files}/memcards` |
| ARMSX3 (PS3) | `{app_files}/config/dev_hdd0/home/00000001/savedata` |
| Cemu | `{app_files}/mlc01/usr/save/00050000` (same layout as on computers) |
| PPSSPP | `{app_files}/PSP/SAVEDATA`, or the memory stick folder the player picked |
| Dolphin | Wii: `{app_files}/Wii/title/00010000` |
| Vita3K | `{app_files}/vita/ux0/user/00/savedata` |
| melonDS | `{app_files}/saves` (games handed over as a link save there) |
| RetroArch | `{shared}/retroarch/saves` (the container's Romora folder) |

  Only SkyEmu's is proven by the CI test; the rest come from each app's source code and need a phone check.
- A game handed over as a `content://` link may not open inside the container. Apps that open games by path (RetroArch) get a copy in the container's Romora folder.
- Apps already installed in Android stay there, and with the container on the Store shows them as not installed: install them again to move them into the container (their old saves stay in the Android copy).

## Trying it

1. Install a normal Romora APK.
2. Install SkyEmu (or RetroArch) from the Store, play a GBA game, quit, and check that the save reaches RomM.
