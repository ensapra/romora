# Catalog format

Romora learns about ports and emulators from small TOML files in `catalog/`.
One file describes one port or one emulator. A port is any native version of a console
game: a static recompilation (N64Recomp, XenonRecomp, …), a port built from a decompilation
(Ship of Harkinian, sm64coopdx, …) or the game's own code on a runtime written for it. Adding a new one is a single pull request.

- Ports go in `catalog/ports/<console>/<id>.toml`
- Emulators go in `catalog/emulators/<id>.toml`

The file name (without `.toml`) must match `id`. `<console>` is the RomM platform slug of the
port's first `[[games]]` entry, the same folder names RomM uses for ROMs (`n64`, `ngc`, `ps2`,
`xbox360`, `switch`, …), not the PC build's platform. A port that covers games on several consoles
goes in its first game's folder. The app, the catalog check and port discovery all read the
subfolders, and `npm run test:contract` fails when a port is in the wrong folder.

Installs follow the same layout: a port goes in `<recomps>/<console>/<id>/`, an emulator in
`<emulators>/<id>/`. Ports installed before this (flat `<recomps>/<id>/`) are still found,
updated and removed where they are; they are not moved.

```text
catalog/ports/
  n64/
    zelda64recomp.toml
    banjorecomp.toml
  xbox360/
    unleashedrecomp.toml
```

## Common fields

| Field | Required | Description |
| --- | --- | --- |
| `id` | yes | Lowercase, dash-separated, unique. Example: `zelda64recomp` |
| `name` | yes | Display name |
| `kind` | yes | `port` or `emulator` (older files say `recomp`, read as `port`) |
| `aliases` | no | Other names people search for it by, e.g. `["soh"]` or a former project name. The game titles of a port and the console names of an emulator are searchable already |
| `description` | no | One or two sentences |
| `tier` | no | Ports: [RecompHaven](https://recomphaven.com)'s quality tier, `S` (Definitive), `A` (Complete), `B` (Playable), `C` (Rough) or `D` (Experimental). Kept up to date by port discovery. Emulators: set by hand, e.g. `D` for an experimental one that should rank after a mature one. Ranks ways to play nobody has voted on yet; votes always count first |
| `homepage` | no | Project page |
| `art` | no | Ports: a picture in the port's own repository (path inside `source.github`, e.g. `icons/512.png`; png, jpg, webp or svg), such as its app icon. Shown on its Store tile when the player's library has no cover for the game. Fetched when shown, never bundled |
| `license` | no | SPDX id of the project's license |

## `[source]`: where Romora downloads it from

GitHub releases, or those of a Forgejo or Gitea server (same releases API).

| Field | Required | Description |
| --- | --- | --- |
| `github` | yes | `owner/repo` (on GitHub unless `forge` is set) |
| `forge` | no | Host name of the Forgejo or Gitea server the repository lives on instead, e.g. `git.eden-emu.dev`. Such entries can't have `art`, and can't be starred as favourites |
| `prerelease` | no | Use pre-releases too. Default `false` |

## `[[builds]]`: one entry per platform

Each build says which file of the latest release to download for a platform. Romora asks
GitHub (or the `forge` server) for the latest release when the player installs or updates, so the catalog never
pins versions.

| Field | Required | Description |
| --- | --- | --- |
| `platform` | yes | `windows-x86_64`, `linux-x86_64`, `linux-aarch64`, `android`, `macos` (universal, or Intel-only that Apple silicon runs through Rosetta), `macos-aarch64` or `macos-x86_64`. A Mac takes its own `macos-<arch>` build first, then the `macos` one. The same fallback applies to `[setup.config]`, `[[bios]] place` and `[[saves]]` |
| `asset` | yes | Regular expression matched against the release's file names. It must match exactly one file. Write it in single quotes, e.g. `'^app-[\d.]+-windows-x64\.zip$'` |
| `github` | no | A different `owner/repo` for this platform, when the project publishes each platform from its own repo |
| `executable` | no | File to run inside the download. Romora finds it when left out (the program whose name best matches the id and name, skipping uninstallers and updaters). On macOS it finds the best matching `.app` and starts the program its `Info.plist` names; `executable` may name the `.app`. Disk images (`.dmg`), also inside a zip, are opened and their apps copied out |
| `args` | no | Launch arguments. `{rom}` is the ROM path, `{saves}` the game's save folder (synced with RomM) and `{install}` the install folder. On computers they may also use the `[setup]` placeholders below except `{config_dir}`, e.g. `{bios.<id>}` for an emulator told where its BIOS is on the command line (ares). Emulators get `["{rom}"]` when left out, ports get none |
| `window` | no | Computers: arguments for the player's game window setting, put before `args`. A table with `fullscreen`, `borderless` and `windowed` lists, e.g. `window = { fullscreen = ["-fullscreen"], windowed = ["-nofullscreen"] }`. `borderless` uses `fullscreen`'s when left out (most emulators' fullscreen is a borderless window already); a mode left out adds nothing. See [Game window](#game-window) |
| `rom_beside_executable` | no | `true` copies the player's ROM next to the program before launch, for ports that look for it there |
| `[builds.android]` | android only | How to hand a game to the emulator app, see below. Put it right below the `platform = "android"` build: TOML attaches it to the `[[builds]]` above it, and the catalog check rejects it on any other build. Romora also uses its `package` to tell whether the app is installed |

### `[builds.android]`: starting an Android emulator app

| Field | Required | Description |
| --- | --- | --- |
| `package` | yes | Application id, e.g. `org.ppsspp.ppsspp`. Romora reads the real id from each APK it downloads and uses that one, so this mostly matters for apps installed from a store. [Verification](#how-entries-are-verified) compares it with the APK on every pull request and every day |
| `activity` | no | Activity to open, e.g. `.PpssppActivity`. Android picks the app's handler when left out |
| `action` | no | Intent action. Default `android.intent.action.VIEW` |
| `data` | no | Intent data. Default `{rom_uri}`; `""` for none |
| `extras` | no | String extras, e.g. `{ ROM = "{rom}", LIBRETRO = "/data/data/com.retroarch/cores/x_libretro_android.so" }` |

`{rom_uri}` is a `content://` link to the ROM through Romora's FileProvider. The emulator app
gets read and write access to that one file for as long as it runs, so ROMs can stay in
Romora's own folders. `{rom}` is the plain path, for apps that can read shared storage
themselves. Romora starts the app with a fresh task each time, so it opens the game rather
than its last screen.

Run `node scripts/release-assets.mjs owner/repo` to list a release's files, and
`node scripts/check-catalog.mjs` to check your patterns against GitHub before opening a
pull request. Every pull request is also [verified for real](#how-entries-are-verified).

## `[[saves]]`: where game saves live (optional)

Where the emulator writes in-game saves, when it can't be told to use `{saves}`. Before a
game starts Romora copies its synced saves there, and after it closes copies them back and
syncs them with RomM. Files named `<ROM name>.<save extension>` (`.sav`, `.srm`, `.mcd`, …)
(and ares' `.ram`, `.eeprom`, `.flash`) are moved; save states are not. Every emulator that
writes in-game saves needs one of the two: `{saves}` in `[setup]`, or `[[saves]]`. Without
either, its saves stay where Romora never looks and are never synced.

| Field | Required | Description |
| --- | --- | --- |
| `platform` | yes | Same values as in `[[builds]]`, or `*` for all |
| `path` | yes | Folder holding the saves. May use `{install}` (install folder), `{program_dir}` (the program's folder, also its working folder) and `{rom_dir}` (the ROM's folder). `{data}` is not supported yet |
| `matching` | no | `rom` (default): files named `<ROM name>.<save extension>`. `changed`: for emulators that name saves their own way in a folder shared by every game (a title and hash, Gopher64): all of the game's synced files are put there before it starts, and the files written while it ran are brought back |

### Saves must be declared

Every emulator has to say what happens to its saves, on each platform it is built for, or
the `every_emulator_declares_its_saves` test fails: point it at `{saves}` in `[setup]`, add
`[[saves]]`, pass `{saves}` in `args`, or use one of these top-level fields:

| Field | Description |
| --- | --- |
| `no_saves` | `true`: the consoles it plays have no in-game saves (Atari 2600) |
| `saves_note` | Why Romora can't sync its saves on the platforms where nothing above applies, finishing the sentence "Saves from X are not synced with RomM: ...", e.g. `"PS3 saves are folders per game inside its dev_hdd0 folder."` |

Players see "Saves from X are not synced with RomM: ..." on every way to play whose saves
stay on the device, and again when the game starts. Android builds always get it: apps keep
saves in their own storage. Ports are judged by their setup profile (`recomplauncher.json`
saves or a `saves` folder) once installed, unless their entry uses the fields above.

## `[[bios]]`: BIOS and firmware files (optional)

BIOS, firmware and key files an emulator needs for a console. Romora keeps them in the BIOS
folder (`<BIOS folder>/<console>`, chosen in the welcome flow and Settings). When the BIOS
source is RomM, before a game every firmware file RomM has for the console that is not in the
folder yet is downloaded there (checked against RomM's SHA-1). Then every required entry must
have a file, or the game stops on the blue setup step with a dialog saying what is missing.
A RomM sign-in from before Romora asked for the `firmware.read` scope is detected and the
dialog asks the player to sign in again.

| Field | Required | Description |
| --- | --- | --- |
| `system` | yes | RomM platform slug of the console, e.g. `psx` |
| `name` | yes | What it is, as read in "DuckStation needs *a PlayStation BIOS*" |
| `files` | yes | File name patterns; `*` matches anything and case is ignored. Any one match is enough |
| `id` | no | Lets `[setup]` values use the file's path as `{bios.<id>}` |
| `optional` | no | `true` when games start without it. Default `false` |
| `hint` | no | Shown instead of the patterns, e.g. `scph5501.bin for US games` |
| `place` | no | Table of platform id (or `*`) → where the emulator wants the file, for emulators that cannot be pointed at the BIOS folder (keys files). Romora copies it there before each game. A path ending in `/` keeps the file's name. Must start with a folder placeholder |

## `[setup]`: emulator auto-setup (optional)

Settings Romora writes into the emulator's own config file before every game, so it starts
fullscreen, finds its BIOS, writes saves where sync sees them and works with a controller,
without the player opening its menus. Supporting a new emulator is only this table.

| Field | Required | Description |
| --- | --- | --- |
| `format` | with `config` | `ini`, `toml` or `json`. JSON files keep every key Romora does not set, in their order |
| `only_existing` | no | `true`: only edit the config file once the program has made it, never create it. For programs that would treat a file without their own version keys as an old one (libultraship ports) |
| `config` | no | Table of platform id → config file path. Must start with a folder placeholder. Platforms left out get no config written |
| `portable` | no | Windows: names created next to the program to turn on portable mode, an empty file (`portable.txt`) or, ending in `/`, a folder (`user/`) |
| `always` | no | Values written before every game, even over the player's changes. Use it for folders Romora owns |
| `defaults` | no | Values written only when the key is missing, so the player's own changes stay |
| `window` | no | Values for the player's game window setting, written before every game like `always`: `[setup.window.fullscreen]`, `[setup.window.borderless]`, `[setup.window.windowed]`. `borderless` uses `fullscreen`'s when left out. See [Game window](#game-window) |

`always` and `defaults` are nested tables: for INI files the table name is the section
(`[setup.always.BIOS]`, `[setup.defaults."ports.qt"]`), for TOML files the full table path
(`[setup.defaults.display.window]`), for JSON files the object path. In JSON a part written
`Name[Field=value,Other=value]` is the item of the `Name` list whose fields have those
values (it is added when missing), e.g. BizHawk's
`[setup.always.PathEntries."Paths[System=GBA,Type=Save RAM]"]`. Strings may use these
placeholders:

| Placeholder | Meaning |
| --- | --- |
| `{saves}` | The game's own save folder, synced with RomM. Point the emulator's save or memory card folder here |
| `{bios}` | The BIOS folder for the game's console |
| `{bios.<id>}` | The file found for the `[[bios]]` entry with that `id` |
| `{rom}`, `{rom_dir}` | The ROM and its folder |
| `{install}`, `{program_dir}` | The install folder, and the folder of the program Romora starts |
| `{app_version}` | The installed release of the emulator (its tag without a leading `v`), for config files that record which version wrote them (BizHawk's `LastWrittenFrom`) |
| `{home}`, `{app_data}`, `{local_app_data}` | Config paths only: the player's own folders, home, and on Windows `%APPDATA%` and `%LOCALAPPDATA%`, for ports that keep their settings there. The config is skipped when the system lacks the folder, or when a `portable.txt` beside the program means it reads its own folder instead |
| `{config_home}`, `{data_home}` | Linux: the emulator's own config and data folders. When the config path uses one, Romora starts the emulator with `XDG_CONFIG_HOME` and `XDG_DATA_HOME` set to them, so its settings live in `<emulators>/.profiles/<id>/` and survive updates |
| `{profile_home}` | macOS: the emulator's own home folder, `<emulators>/.profiles/<id>/home`. When the config path uses it, Romora starts the emulator with `HOME` set to it, for emulators that keep their settings under `$HOME/Library/Application Support` (DuckStation, PCSX2). App bundles are never written into, since that would break their signature |

Unknown placeholders fail the catalog check. Write booleans and numbers as TOML values
(`StartFullscreen = true`); for INI files they become `true`/`false` and digits.

### Game window

On computers the player picks Fullscreen, Borderless window or Windowed in Settings (it is
hidden on Android). Romora asks for it with the `window` arguments of each `[[builds]]` entry and
`[setup.window]` values; an entry with neither starts the way it always does. Prefer a command-line option
when the program has one, and add a config value only for what it would otherwise remember
from last time (mGBA's `fullscreen`). Check options against the project's own source.

| Entry | Fullscreen | Borderless | Windowed |
| --- | --- | --- | --- |
| ares | `--fullscreen` | `--pseudofullscreen` | nothing added (ares does not remember fullscreen) |
| Azahar | `--fullscreen` | as fullscreen | `--windowed` |
| Cemu | `-f` | as fullscreen | `--fullscreen=false` (Cemu remembers fullscreen otherwise) |
| DuckStation, PCSX2 | `-fullscreen` | as fullscreen | `-nofullscreen` |
| melonDS, Vita3K | `--fullscreen` | as fullscreen | nothing added (neither remembers fullscreen) |
| mGBA | `-f` | as fullscreen | config `fullscreen = 0` |
| PPSSPP | `--fullscreen` | as fullscreen | `--windowed` |
| RPCS3 | `--fullscreen` | as fullscreen | nothing added (unless "Start games in fullscreen mode" is on in RPCS3) |
| shadPS4 | `--fullscreen true` | as fullscreen | `--fullscreen false` |
| xemu | config, exclusive (replaces a choice made inside xemu) | config, not exclusive | config |
| Xenia Canary | `--fullscreen=true` | as fullscreen | `--fullscreen=false` |

Ports keep the window mode in their own settings file, so `[setup.window]` writes just that
key and leaves the rest of the file alone:

| Ports | File | Key |
| --- | --- | --- |
| N64Recomp ports (Zelda 64, Banjo, Goemon 64, Mario Kart 64, Blast Corps, Conker, DK64, Harvest Moon 64, Rush 2, Snowboard Kids 2, Star Fox 64, Wave Race 64) | `graphics.json` in `%LOCALAPPDATA%\<Program>` or `~/.config/<Program>` | `wm_option` = `Fullscreen` or `Windowed` |
| libultraship ports (Ship of Harkinian, 2 Ship 2 Harkinian, Starship, SpaghettiKart, PaperBoat), Windows | their `.json` next to the program, once they have made it | `Window.Fullscreen.Enabled`, and `SdlWindowedFullscreen` (borderless) in `CVars` |
| Unleashed Recompiled | `%APPDATA%\UnleashedRecomp\config.toml` | `[Video] Fullscreen` |

Not supported yet, so they start as they always do: Flycast, Snes9x (it remembers
fullscreen in its own file, so a flag alone would stick), libultraship ports on Linux, ports
in portable mode (a `portable.txt` the player added), and every other port until its
settings file has been checked.

Example (DuckStation, shortened):

```toml
[setup]
format = "ini"
portable = ["portable.txt"]

[setup.config]
windows-x86_64 = "{program_dir}/settings.ini"
linux-x86_64 = "{config_home}/duckstation/settings.ini"
macos = "{profile_home}/Library/Application Support/DuckStation/settings.ini"

[setup.always.BIOS]
SearchDirectory = "{bios}"

[setup.always.MemoryCards]
Directory = "{saves}"

[setup.defaults.Main]
StartFullscreen = true
```

Find the keys in the emulator's source or in a config file it wrote, never by guessing:
a wrong key is silently ignored by most emulators.

## Port-only fields

| Field | Required | Description |
| --- | --- | --- |
| `method` | yes | How it was made: `recomp` (static recompilation), `decomp` (built from a decompilation) or `runtime` (the game's own code on a runtime written for it) |
| `requires` | no | What the player supplies, e.g. `Your own US N64 ROM (.z64)`. Shown before install |

Ports only link to the project's own GitHub releases. Never add a port whose download
contains game data (assets, music, textures) or a closed-source tool.

### `[[games]]`

Each port lists the game (or games) it is a port of. Romora uses this to show the port
on that game's page next to the emulators that can run it, and to pick the player's ROM
to set it up.

| Field | Required | Description |
| --- | --- | --- |
| `platform` | yes | RomM platform slug, e.g. `n64` |
| `title` | yes | Game title. Matched ignoring case and punctuation |
| `sha1` | no | Accepted ROM hashes. When given, only matching ROMs qualify |

## Emulator-only fields

| Field | Required | Description |
| --- | --- | --- |
| `systems` | yes | RomM platform slugs this emulator runs, e.g. `["psx"]` |

## Example

See [`catalog/ports/n64/zelda64recomp.toml`](../catalog/ports/n64/zelda64recomp.toml) and
[`catalog/emulators/rpcs3.toml`](../catalog/emulators/rpcs3.toml) (one repo per platform).

### `[setup.achievements]`: RetroAchievements sign-in (optional)

When the player signs in to RetroAchievements in Romora (Settings › Achievements, with their
password once), these values are written before every game, like `always`. When they are not
signed in, nothing here is written or removed.

| Field | Required | Description |
| --- | --- | --- |
| `values` | no | Nested table of values, like `always` |
| `token_file` | no | A file that holds only the login token, for emulators that keep it outside their config, e.g. `{config_dir}/ppsspp_retroachievements.dat` |

Besides the placeholders above (and `{config_dir}`, the config file's folder), these may use:

| Placeholder | Meaning |
| --- | --- |
| `{ra.user}` | The RetroAchievements user name |
| `{ra.token}` | The login token, as emulators keep it after signing in. Never the password |
| `{ra.token_duckstation}` | The token sealed the way DuckStation stores it |
| `{ra.login_time}` | Unix seconds of the sign-in |

```toml
[setup.achievements.values.Achievements]
Enabled = true
Username = "{ra.user}"
Token = "{ra.token}"
LoginTimestamp = "{ra.login_time}"
```
## Finding new ports

Every Monday `.github/workflows/discover-ports.yml` runs `scripts/discover-ports.mjs`. It reads
the [Recompiled games list](https://github.com/wangxiaoxiang5599/recompiled-games-list)
(CC BY 4.0; entries marked Working with a GitHub repo) and GitHub topics, drafts an entry for
every port with a Windows or Linux download that the catalog does not have, and opens one pull
request (branch `catalog/discovered-ports`) to review. Check each draft's game title, console
and `requires` before merging. To turn a port down, delete its file from that branch and add
its `owner/repo` to `catalog/discovery-ignore.txt`; closing the pull request unmerged turns
down every port in it. If Actions may not open pull requests in the repository, the job opens
an issue with the same list instead (Settings › Actions › General › "Allow GitHub Actions to
create and approve pull requests" lets it open the pull request).

## How entries are verified

A catalog entry is only merged once it is proven to install and start, and every entry is
proven again each day, because upstream projects rename files and move things without notice.
Each check uses the app's own code (`src-tauri/src/catalog_verify/`), so what passes is what
players get.

| When | What runs | Where |
| --- | --- | --- |
| Every pull request | Strict format check of every entry (`cargo test`): unknown or misspelled keys (`pakage`, `[build.android]`), unknown placeholders, bad platforms, an emulator that doesn't say where its saves go | Test jobs |
| Pull requests touching `catalog/` | Quick check: right file and folder, each `asset` pattern matches exactly one file of the latest release, `art` exists (`node scripts/check-catalog.mjs`) | Catalog check |
| Pull requests touching `catalog/` | The entries it adds or changes are installed for real, below | Test (Linux, Windows, macOS) |
| Pull requests changing install code | Every entry is installed for real, so a change to unpacking or program picking can't break entries that worked | Test (Linux, Windows, macOS) |
| Every day | Every entry is installed for real; problems open the issue "Catalog entries fail verification", closed again once all pass | Verify catalog |

Installing for real means, for each build, on the system it is for (Linux also checks
`linux-aarch64` and `android`, macOS all `macos*` builds):

| Check | Fails when |
| --- | --- |
| `format` | The file doesn't parse, has keys Romora doesn't read, or breaks a rule on this page |
| `release` | The repository has no release, or no file of the latest one matches `asset` |
| `download` | The file can't be downloaded, or its SHA-256 differs from the one GitHub publishes |
| `unpack` | Romora can't unpack it (zip, 7z, tar, .dmg on macOS; anything else is kept as is) |
| `program` | No program is found (or `executable` names a missing file), it is an installer, or it is for another system or processor (a Windows exe that is 32-bit ARM, a Linux build that is arm64, a Mac build without Apple silicon or Intel code) |
| `start` | The program can't start on its own system: a missing DLL or library inside the app, the wrong file type. A program that starts and then quits or crashes is only a warning, since the test machines have no GPU, ROM or controller |
| `app id` (Android) | The app id inside the APK is not `[builds.android] package`, or the android build has no `[builds.android]` |
| `activity` (Android) | The APK has no activity named `activity`, so Romora couldn't open games in it |
| `art` | The picture is missing or not an image |

Warnings (⚠️) don't block a merge, failures (❌) do. The Test job's summary shows a table of
every check. To run it yourself (Linux needs `xvfb-run` for the start check, Android checks
need `ANDROID_HOME` with build-tools):

```sh
CATALOG_VERIFY="catalog/emulators/mgba.toml" cargo test --manifest-path src-tauri/Cargo.toml --lib verify_catalog_entries -- --ignored --nocapture
```

Downloaded programs only ever run on GitHub's throwaway machines, with a read-only token and
no secrets.
