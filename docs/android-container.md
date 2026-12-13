# App container on Android (experimental)

**Status:** a spike on its own branch. It is not in releases, and nothing about it is tested on a phone yet.

## Why

Most Android emulators keep their saves in their own private folder, and Romora can't open that folder. In the container build, Romora installs emulator and port APKs into its own app container instead of into Android. Apps there run as Romora:

- their private folders are inside Romora's storage
- what they see as shared storage (`/storage/emulated/0`) is redirected into Romora's own folder

So Romora reads and writes their saves directly. It needs no "All files access", no folder picker and no Shizuku.

## How it fits

| Piece | Where |
| --- | --- |
| Engine | [WhiteBox](https://github.com/ensapra/WhiteBox) (Apache-2.0), Romora's fork of [NewBlackbox](https://github.com/ALEX5402/NewBlackbox), pinned commit, built from source |
| Build wiring | `scripts/android-container.mjs`, run after `android-setup.mjs`, only by `.github/workflows/android-container.yml` |
| Kotlin | `src-tauri/android-container/`: `RomoraApplication` starts the engine, `ContainerPlugin` installs, lists, starts and removes apps |
| Rust | `src-tauri/src/platform/container.rs`; `applications.rs` sends installs and uninstalls there when it's on; the launcher starts container apps there; `shared_root_for` points `{shared}` and `{storage}` into the container |
| Setting | Settings › Store › Experimental › "Install Android apps inside Romora" (shown only in the container build) |

The container build has the app id `com.ensapra.romora.container`, so it installs next to the normal Romora and keeps its own folders.

Normal builds don't include the engine or the plugin. `container::available` is false there, so nothing changes.

## Choices made for safety

- WhiteBox removes NewBlackbox's crash log upload (it sent logcat and device details to a third-party server), its VPN service and the demo app.
- Romora also turns off the engine's daemon service (an always-on notification) and installs from inside the container.

## Known gaps and risks

- Every Android release can break the engine, because it hooks Android internals. Play Protect and antivirus apps may flag the build.
- NewBlackbox's manifest asks for 226 permissions. WhiteBox keeps the 13 that emulators and ports use (network, Bluetooth controllers, sound and microphone, staying awake, notifications, the engine's own service) and drops the rest: SMS, calls, contacts, calendar, location, accounts, launcher badges and hardware requirements. Romora's own permissions stay as they are. The engine's roughly 300 placeholder components remain, because apps inside run in them.
- The container build targets SDK 28, as the engine's demo does. On Romora's usual target, the engine couldn't read APKs ("parser apk error"), because Android blocks the internal APK parser it uses for apps that target newer versions.
- Saves only sync for apps whose Addon gives an Android save path: `{shared}`, `{storage}`, or `{app_files}` for the app's own `Android/data/<package>/files` folder (SkyEmu). Saves in `/data/data/<app>` need another placeholder, which isn't added yet.
- A game handed over as a `content://` link may not open inside the container. Apps that open games by path (RetroArch) get a copy in the container's Romora folder.
- Apps already installed in Android stay there. Only new installs go into the container.

## Trying it

1. Run **Actions › Android container (experimental)** on the branch, or push to it.
2. Install the `romora-android-container` artifact.
3. Turn on Settings › Store › Experimental.
4. Install SkyEmu (or RetroArch) from the Store, play a GBA game, quit, and check that the save reaches RomM.
