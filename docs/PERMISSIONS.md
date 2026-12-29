# Permissions and privacy

What Romora can access on your device, what it connects to, and why. The short version is in
the [README](../README.md#permissions-and-privacy).

**In short:** Romora has no telemetry, analytics, ads or crash reporting. It has no account or
server of its own. It only talks to the services listed below, and only sends anything about you
when you sign in to something or choose to send a bug report.

## Android permissions

| Permission | Shown as | Why Romora needs it |
| --- | --- | --- |
| `INTERNET` | (granted automatically) | Download ports, emulators, artwork and updates, and talk to your RomM server. |
| `REQUEST_INSTALL_PACKAGES` | Install unknown apps | Install emulators from the catalog and Romora's own updates. Romora downloads the APK and opens Android's install screen; you confirm every install yourself. |
| `REQUEST_DELETE_PACKAGES` | (no prompt) | Lets Remove, and installing over a copy from elsewhere, open Android's uninstall screen for an emulator. You confirm every uninstall. |
| `QUERY_ALL_PACKAGES` | (no prompt) | See which emulator apps are already installed, so Romora can launch them and offer updates. Emulators' app ids are read from the APK Romora downloads and can differ from the catalog's, so Romora asks to see all apps. It only checks for emulators; the list is never sent anywhere. |
| `MANAGE_EXTERNAL_STORAGE` | All files access | Keep games and saves in a shared Romora folder that emulator apps such as RetroArch can open by path, and sync RetroArch's saves from there. Asked once in the welcome flow; you can turn it off in Android's settings. |
| `READ_` / `WRITE_EXTERNAL_STORAGE` | Files and media | The same shared folder on older Android versions only (up to Android 10 and 12). |
| `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_SPECIAL_USE` | (no prompt) | While a game Romora started is open (and its saves sync with RomM), a "Playing …" notification keeps Romora running, so the game's saves upload as soon as it closes instead of the next time you open Romora. It stops once they synced. Once you are signed in to RomM and have played a game through Romora, another notification stays: it lets Romora sync a save when you close a game you opened yourself, or lock the device in one. You can hide it in Android's notification settings. |
| `POST_NOTIFICATIONS` | Notifications | Shows that notification, and "Open Romora to sync …'s saves" if Android closed Romora during play. Without it Romora still runs and syncs; you just don't see the notification. |
| `RECEIVE_BOOT_COMPLETED`, `ACCESS_NETWORK_STATE` | (no prompt) | Sync saves without opening Romora, once you are signed in to RomM and have played a game through it. Android then starts a short check now and then, also after a restart of the device, when there is a connection. Romora's window isn't opened. |
| `PACKAGE_USAGE_STATS` | Usage access | Optional, allowed in Android's settings (Apps › Special app access › Usage access). Lets Romora see the game it started leave the screen (closed, or another app opened) so its saves sync straight away. Romora only looks at that game's app, only while it is open, and nothing leaves the device. Without it, saves sync when you're back in Romora. Signed in to RomM, Romora also looks, while the screen is on, for any app you play games in leaving the screen, also when you opened it yourself. |

Folders you pick as a game source go through Android's own folder picker (Storage Access
Framework); Romora only gets access to the folders you choose there.

Romora's own folders (games, imported games, saves, BIOS, shortcuts) show in Android's Files app
under "Romora", so you can copy, move, rename and delete files there; the game and saves folder
buttons open them. Only Android's Files app and pickers can reach them, and nothing else in
Romora's storage (settings, sign-ins, caches) is shown.

The ports and emulators Romora installs get a small save bridge (Settings › Store › "Sync saves
of Android apps", on unless you switch it off), so Romora can read and write the saves they keep
to themselves. Only your Romora can use it: each request is checked against its signing key. It
adds no permission to those apps. See [android-patching.md](android-patching.md).

Romora is not distributed on Google Play. APKs come from this repository's
[releases](https://github.com/ensapra/romora/releases) and are all signed with the same key.

## Windows, macOS and Linux

The desktop app asks for no special operating system permissions. It runs as your user and
reads and writes only:

- the folders you choose in the welcome flow and Settings (games, saves, BIOS, emulators, ports),
- the config files of emulators and ports that Romora installs or sets up (to apply settings,
  BIOS paths, controller and window options, and RetroAchievements sign-in),
- its own app data folder (settings, cache, logs).

It starts emulators and ports as normal programs when you press Play. Desktop builds update
themselves from signed update bundles. On macOS the app is unsigned and not notarized, so macOS
asks you to allow it under System Settings > Privacy & Security the first time.

Romora never deletes or overwrites existing files in the folders you choose.

## What Romora connects to

| Service | When | What is sent |
| --- | --- | --- |
| GitHub (github.com, api.github.com, raw.githubusercontent.com) | Browsing and installing ports and emulators, checking for updates, Addon sources | Ordinary download and API requests. Nothing about you unless you sign in. |
| Other official download sites (for example buildbot.libretro.com, git.eden-emu.dev) | Installing a catalog entry hosted there | Ordinary download requests. |
| Your RomM server | Only if you add one | Your RomM user name and password when you sign in, then requests for your games, artwork and saves. Romora warns before sending a password over plain `http`. |
| libretro-thumbnails (thumbnails.libretro.com) | Looking up box art, if that artwork source is on | The game's name. |
| App icons (apt.izzysoft.de, f-droid.org, github.com) | Showing an emulator icon its Addons don't give, while the App icons switch in Settings › Addons is on (default) | The app's Android id or GitHub owner, as part of the picture address. |
| RetroAchievements (retroachievements.org) | Only if you sign in to RetroAchievements | Your user name and web API key, and game hashes to find achievement sets. |
| Romora GitHub App | Only if you sign in with GitHub | See below. |

## Optional GitHub sign-in

Signing in with GitHub is optional. It uses GitHub's device flow (you enter a code on
github.com) and gives Romora a token for the **Romora GitHub App**, which can only:

- read and write Discussions on this repository (community score votes),
- read your stars (to sync favourites),
- read and write your gists (settings sync).

It cannot touch your code or repositories. Settings sync keeps only harmless preferences, such as
theme, layout options and favourites, in a **secret gist on your own account**, optionally encrypted with a
passphrase. It never syncs passwords, tokens or folder paths. See [settings-sync.md](settings-sync.md).

## Where your sign-ins are stored

RomM and GitHub tokens are kept in your operating system's credential store (Windows Credential
Manager, macOS Keychain, Linux Secret Service). Where there is none (Android, or Linux without a
Secret Service), they go in a file in Romora's private app folder that only your user can read.
The RetroAchievements sign-in is kept in its own file there, also readable only by your user.
None of these leave your device except to sign in to the service they belong to.

Your RomM password is never stored. When you sign in, Romora asks RomM (newer versions) for its own
API token, named "Romora (Windows)" or similar, so you stay signed in for good. You can see and
revoke it in your RomM profile; signing in again revokes the old one (signing out does too on RomM versions that let a token revoke itself). Older RomM
servers keep their usual sign-in, which Romora renews quietly while you use it.

## Logs and bug reports

Romora keeps a local log (up to about 3 MB) with tokens and passwords masked. Nothing is sent
unless you use **Report a bug**: you see the exact text first, personal details are scrubbed,
and it is filed as a GitHub issue on this repository (with your account if you are signed in,
or by opening GitHub's new-issue page in your browser).
