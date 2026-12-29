# Addon entries

An Addon's catalog is a list of **entries**, one per port or emulator. A `data` file
(`entries.json`) holds them as written; a catalog script returns the same shape. This page lists
the fields. How an Addon is packaged, fetched and updated is in [addons.md](addons.md).

The fields are JSON. Where this page shows TOML-style headings, read them as JSON keys:
`[[saves]]` is the entry's `saves` array, `[setup]` its `setup` object, `[builds.android]`
a build's `android` object, and `[setup.achievements]` the `achievements` object inside `setup`.
Examples in TOML translate one to one (`[setup.always.Main]` is `"setup": {"always": {"Main": {...}}}`).

The [Romora](../addons/romora/entries.json) Addon is the reference: it has
emulators with setup, BIOS and saves, and ports with save folders.

## Common fields

| Field | Required | Description |
| --- | --- | --- |
| `id` | yes | The Addon's own id for it (lowercase, unique within the Addon). Romora's project id comes from `source.repo`, not from this |
| `name` | yes | Display name |
| `kind` | yes | `port` or `emulator` |
| `method` | ports | `recomp`, `decomp` or `runtime` |
| `requires` | no | What the player supplies, e.g. `Your own US N64 ROM (.z64)`. Shown before install |
| `aliases` | no | Other names people search for it by |
| `description` | no | One or two sentences |
| `tier` | no | `S` to `D`, ranks options nobody has picked yet |
| `homepage` | no | The source's own page for it (shown as "open on <Addon>") |
| `added` | no | `YYYY-MM-DD` it appeared in the source, for "New" rows |
| `license` | no | SPDX id |
| `art` | no | `{icon, cover, hero, logo}`: `https://` picture URLs, fetched when first shown and kept in the app's cache folder |
| `rating` | no | `{score, count}` from the source's own reviews, score 0 to 5 |
| `popularity` | no | Players or downloads the source counts, for sorting |
| `ai` | no | `generated` (mostly made with AI) or `assisted`, as the source says. Shown as a tag; players can hide `generated` ones (Settings › Store) |
| `ended` | no | Why it won't be updated any more (the project ended or its repository is archived). Shown as a note; ranks it lower |
| `reports` | no | `{broken, issues}`: players' reports on the source. Not used for now |
| `unsupported` | no | Why Romora can't install it (installer only, builds from source, ...). The entry is still listed, honestly marked |
| `manual_steps` | no | Steps the player does by hand, shown on its page |
| `profile` | no | A RecompLauncher-style `recomplauncher.json` object, written into the install when the release carries none |
| `pins` | no | File name to SHA-256 for downloads the source has checked |

## `source`: where it comes from

| Field | Required | Description |
| --- | --- | --- |
| `repo` | yes | `owner/repo`. This is the project's identity: entries from different Addons with the same repo (case ignored) are one project. A project id is `owner--repo`. May be `""` for an Android app off any forge (a download `page` or a `store` build): its Android app id is then its identity (`android--<app id>`), and it joins any project another Addon lists with the same Android app id |
| `forge` | no | Host of a Forgejo or Gitea server the repo lives on, e.g. `git.eden-emu.dev`. The project id becomes `host--owner--repo` |
| `gitlab` | no | `true` for a GitLab project (listed; releases are not read yet) |
| `renamed_from` | no | Former `owner/repo` names, so a renamed project still merges with older lists and installs |
| `page` | no | Releases read off the project's own download page instead of a forge, below |

### `source.page`: a download page

Read the way Obtainium reads an HTML source: the newest matching link becomes a release with one
file (give the build `glob: "*"`).

| Field | Required | Description |
| --- | --- | --- |
| `url` | yes | https address of the page (HTML, or a JSON listing) |
| `links` | no | Regular expression a download address must match. Default: addresses ending in `.apk` |
| `follow` | no | Patterns of links to open first, one per page on the way |
| `anywhere` | no | `true` finds addresses anywhere in the text, not only in links (JSON listings) |
| `no_sort`, `reverse`, `by_file` | no | Take the first match as listed; the lowest instead of the highest; sort by file name only |
| `version` | no | Regular expression for the version, on the address (or the page with `version_from_page`) |
| `version_groups` | no | How the groups make the version, e.g. `$1.$2`. Default `$1`. Without `version`, the file name is the version |
| `user_agent` | no | User-Agent the site wants |

## `builds`: one per platform

When the Addon has the `releases` capability, its releases script gives the files and the builds
only say how to run them. Otherwise Romora reads the repo's GitHub (or forge) releases and the
build picks the file.

| Field | Required | Description |
| --- | --- | --- |
| `platform` | yes | `windows-x86_64`, `linux-x86_64`, `linux-aarch64`, `android`, `macos` (universal or Intel via Rosetta), `macos-aarch64` or `macos-x86_64`. A Mac takes its own `macos-<arch>` build first, then `macos` |
| `asset` | one of | Regular expression matched against release file names; must match exactly one file |
| `glob` | one of | The same as a shell pattern, e.g. `*-win64.zip` |
| `url` | one of | A download on the project's own server, `{version}` for the release tag without a leading `v` |
| `repo` | no | A different `owner/repo` for this platform (RPCS3 publishes each platform from its own repo) |
| `executable` | no | File to run, may be a glob. Romora picks the best match when left out or when the named one is missing |
| `args` | no | Launch arguments: `{rom}`, `{saves}`, `{install}` and the `setup` placeholders, e.g. `{bios.<id>}`. Emulators get `["{rom}"]` when left out. A port's arguments that hand it the game (`--dvd {rom}`) are only passed when the player turns on "Skip to game" for that game; by default a port opens its own launcher |
| `window` | no | `{fullscreen, borderless, windowed}` argument lists for the player's game window setting, see [Game window](#game-window) |
| `rom_beside_executable` | no | `true` copies the ROM next to the program first |
| `detaches` | no | Windows and Linux: `true` when the program starts the game as a separate process and closes. The session, and so the save sync, then waits until every program of the install has closed |
| `android` | android only | How to hand a game to the app, below |
| `abis` | no | Android: processor types the APK runs on (`arm64-v8a`, `armeabi-v7a`, `x86_64`, `x86`). Other devices don't see it in the Store |
| `min_sdk` | no | Android: the oldest Android API level the APK runs on |
| `signer` | no | Android: SHA-256 of the APK's signing certificate (hex). An APK signed by anyone else is refused |
| `store` | no | https page (e.g. Google Play) the player installs the app from themselves, for apps Romora can't download. Install shows a short message and opens it; Romora finds the app once Android has it, by its `android.package` |

### `android`: starting an Android emulator app

| Field | Required | Description |
| --- | --- | --- |
| `package` | yes | Application id, e.g. `org.ppsspp.ppsspp`. Romora reads the real id from each APK it downloads and uses that one, so this mostly matters for apps installed from a store. |
| `activity` | no | Activity to open, e.g. `.PpssppActivity`. Android picks the app's handler when left out |
| `action` | no | Intent action. Default `android.intent.action.VIEW` |
| `data` | no | Intent data. Default `{rom_uri}`; `""` for none |
| `extras` | no | String extras, e.g. `{ ROM = "{rom}", LIBRETRO = "/data/data/{package}/cores/{core}_libretro_android.so" }` |
| `rom_path` | no | `true` for apps that open the game by file path (`{rom}`): Romora copies it into its shared folder first, `<storage>/Romora/games/<console>/`. Needs "All files access" |
| `rom_pick` | no | `true` for apps that take no game from outside, so the player picks it in the app once. Before the first session Romora copies it to `<storage>/Romora/games/<console>/` and says where it is; a game already in shared storage is not copied |
| `cores` | no | For apps that cover many consoles: a value per console (RomM platform slug) for `{core}`, e.g. `gba = "mgba"`. A console left out can't be played with the app |
| `config` | no | A `key = "value"` settings file the app is told to use (RetroArch's format): `file` (inside `{shared}/`) and `values`, set before every game. Other lines in the file stay as the app saved them |

Values may use `{shared}` (Romora's shared folder, `<storage>/Romora`, once the player allows
"All files access"), `{package}` (the app being started) and `{core}`.

`{rom_uri}` is a `content://` link to the ROM through Romora's FileProvider. The emulator app
gets read and write access to that one file for as long as it runs, so ROMs can stay in
Romora's own folders. `{rom}` is the plain path, for apps that can read shared storage
themselves. Romora starts the app with a fresh task each time, so it opens the game rather
than its last screen.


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
| `path` | yes | Folder holding the saves. May use `{install}` (install folder), `{program_dir}` (the program's folder, also its working folder), `{rom_dir}` (the ROM's folder) and, on Android, `{shared}` (Romora's shared folder) or `{storage}` (the root of shared storage, read with "All files access"), `{app_files}` (the app's own `Android/data/<package>/files` folder) or `{app_data}` (its private `/data/data/<package>` folder), which Romora reads only in apps it installed with its save bridge, see [android-patching.md](android-patching.md)). `{disc_region}` is the game disc's region folder, `USA`, `EUR` or `JAP` from its game ID (ISO, RVZ, WIA, CISO), for GameCube ports that keep one memory card per region (Dusklight); any of the three when the disc can't be read. A `*` segment stands for the folder there (the newest when several); `a|b` lists the names a segment may be (`USA|EUR|JAP`): the one that already holds the rest of the path wins, else the first name. `{data}` is not supported yet. An Android app's saves sync only with an `android` entry under `{shared}`, `{storage}`, `{provider}`, or `{app_files}`/`{app_data}` with the save bridge (on unless switched off) |
| `matching` | no | `rom` (default): files named `<ROM name>.<save extension>`. `changed`: for emulators that name saves their own way in a folder shared by every game (a title and hash, Gopher64): all of the game's synced files are put there before it starts, and the files written while it ran are brought back. `tree`: the folder, sub-folders included, is this game's alone (a port's own save folder); it syncs as one archive in the game's save folder. `game_folders`: each sub-folder is one game's saves (PSP `SAVEDATA`, 3DS and Wii title folders); the game's are the ones it wrote while it ran plus the ones it already had, synced as one archive per game |
| `systems` | no | Only for these consoles (a multi-console emulator whose PSP core saves elsewhere). A location for the game's console wins over the general one |
| `layout` | no | A name for the save folder's layout, e.g. `psp-savedata`. Entries with the same layout (an emulator and its libretro core, or one emulator on two systems) share the game's archive, so a save made in one is there in the other. Lowercase letters, digits and `-` |
| `first` | no | What the `*` segments of `path` are called before the program has made them, in order, when they are the same on every device (Azahar's two folders of 32 zeros). The save is then in place at the first start |
| `users` | no | Switch emulators of the yuzu family (Eden, Eglantine, Lichii): the path of their `profiles.dat`, whose first user names the `*` folder. On computers Romora makes the file with one user when the emulator has none, so the save is in place at the first start; one that is there is never changed |
| `find` | no | The folder is one the player picks in the program itself (PPSSPP's memory stick, Azahar's user folder). `marker`: a file or folder inside it that proves it is the one (`SYSTEM/ppsspp.ini`); `pick`: the folder Romora suggests and creates (`{storage}/PSP`); `search`: where else to look, two folders deep (the suggested folder's parent when left out). Use `{found}` in `path` for the folder found. Until it is found, Play tells the player which folder to pick |

| `provider` | no | Android: the app shares its own folder through Android's file picker (its document provider; Dolphin's is `{package}.user`). `path` then starts with `{provider}`, e.g. `{provider}/Wii/title/00010000`. The first time the game is played, Android's folder picker opens at that folder and the player taps "Use this folder"; Romora then keeps a private copy of that part of the folder in step (copied in before the game, back after it; nothing is deleted there) |

`path` may also hold `*` segments for folders whose names differ per device (3DS
`Nintendo 3DS/*/*/title/00040000`): the folder there is used, the most recently changed one
when there are several.

### `[save_shape]`: a port's save inside its folder (optional, rarely needed)

Romora recognises a save by the files in it, not by its name: a ZIP with missing, extra or
other folders goes where the port's own files are, or below the save folder its setup profile
names. Only a port that keeps its save below a folder nothing names needs this (Longshot's fixed
user id).

| Field | Required | Description |
| --- | --- | --- |
| `files` | yes | Files that prove a folder holds the save (`slot_*/progress.sav`) |
| `folder` | yes | Where they belong, starting with the name of the port's save folder (`save/5a3c…0001`) |
| `same_as` | no | Programs that keep the very same files: `layout` is their `[[saves]]` layout, `folder` the game's folder there (a Switch title id). The newer save goes over to the other before it starts; the player is asked the first time when both have progress |

### Saves must be declared

Every emulator has to say what happens to its saves, on each platform it is built for, or
the `every_emulator_declares_its_saves` test fails: point it at `{saves}` in `[setup]`, add
`[[saves]]`, pass `{saves}` in `args`, or use one of these top-level fields:

| Field | Description |
| --- | --- |
| `no_saves` | `true`: the consoles it plays have no in-game saves (Atari 2600) |
| `saves_note` | Why Romora can't sync its saves on the platforms where nothing above applies, finishing the sentence "Saves from X are not synced with RomM: ...", e.g. `"PS3 saves are folders per game inside its dev_hdd0 folder."` |

### `save_formats`: which save file it writes (optional, emulators)

Lets players see, in Ways to play and the download picker, whether the game's current save
works with this emulator ("Your current save works here", "Starts without your current save",
"May not use your current save" when no entry says). Two emulators with the same `format` for
a console share saves: before the game starts, Romora copies the newest one to this
emulator's file name (mGBA `Game.sav` becomes RetroArch `Game.srm`). Only add what you have
checked; leave an emulator out rather than guess.

| Field | Description |
| --- | --- |
| `systems` | RomM platform slugs this applies to |
| `ext` | The save file's extension without the dot (`sav`, `srm`, `SaveRAM`) |
| `format` | Layout id. `raw`: the cartridge's save memory as is. `bizhawk-gba`: BizHawk's GBA buffer (the raw save padded to 128 KiB with 0xFF), which Romora converts to and from `raw`. Anything else (`bizhawk`) only matches itself |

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
| `place` | no | Table of platform id (or `*`) → where the emulator wants the file, for emulators that cannot be pointed at the BIOS folder (keys files). Romora copies it there before each game. A path ending in `/` keeps the file's name. Must start with a folder placeholder. In the player's own folders (`{home}`, `{app_data}`, `{local_app_data}`) a file already there is never replaced, and a failed copy never stops the game |
| `known` | no | Good dumps of this file: `[{ name, size, md5 }]`. Left out, the console's known dumps are used |
| `verified` | no | `true`: only a file matching one of `known` by checksum counts (several region files sharing one name). Default `false` |

Romora also knows the good dumps for each console (name, size and MD5, from retrobios'
metadata through the retrobios Addon). When several files match, a known dump wins,
and the missing-file dialog names the known files when the entry has no `hint`.

## `[setup]`: emulator auto-setup (optional)

Settings Romora writes into the emulator's own config file before every game, so it starts
fullscreen, finds its BIOS, writes saves where sync sees them and works with a controller,
without the player opening its menus. Supporting a new emulator is only this table.

| Field | Required | Description |
| --- | --- | --- |
| `format` | with `config` | `ini`, `toml` or `json`. JSON files keep every key Romora does not set, in their order |
| `only_existing` | no | `true`: only edit the config file once the program has made it, never create it. For programs that would treat a file without their own version keys as an old one (libultraship ports) |
| `config` | no | Table of platform id → config file path. Must start with a folder placeholder. Platforms left out get no config written |
| `portable` | no | Names created next to the program to turn on portable mode, an empty file (`portable.txt`) or, ending in `/`, a folder (`user/`). Created on Windows, and for ports on Linux too, so a port keeps everything in the Ports folder (never inside a macOS app bundle) |
| `env` | no | Table of platform id → environment variables that tell the program where to keep its data, e.g. `SHIP_HOME = "{program_dir}"`. Each value is a folder inside the install (`{install}`, `{program_dir}`, or an own folder such as `{config_home}`), created before the game |
| `adopt` | no | Table of platform id → list of `{ from, to }`: where the program kept its data before it ran portable (`{local_app_data}/Zelda64Recompiled`) and its portable place (`{program_dir}`; for an AppImage `{install}`, as its program folder changes with every release). Copied once, before the first game; files already in `to` are never replaced and `from` is left alone. Done ones are listed in `.romora-adopted` inside `to`. For a program that kept its data in the folder of each release, `from` may be `{install}/Game-*/data`: the folder played last is used. `if_empty = true` skips the source when `to` already has files; use it for save folders, so two installs' saves never mix |
| `profile` | no | Linux: `true` starts the emulator with its own XDG folders (`{config_home}`, `{data_home}`, `{cache_home}`) inside its install even when no config path or BIOS place uses them: for emulators with no portable switch on Linux (RPCS3, PPSSPP, melonDS, Vita3K) |
| `always` | no | Values written before every game, even over the player's changes. Use it for folders Romora owns |
| `defaults` | no | Values written only when the key is missing, so the player's own changes stay |
| `sync` | no | Settings that mean the same on every device (not used by Romora now), see [below](#setupsync-settings-that-follow-the-player) |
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
| `{config_home}`, `{data_home}`, `{cache_home}` | Linux: the emulator's own config, data and cache folders, `config/`, `data/` and `cache/` inside its install. When a config path, BIOS place or `profile` uses them, Romora starts the emulator with `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` set to them, so everything it keeps stays in its install and survives updates. What older Romora kept in `<emulators>/.profiles/<id>/` is copied in once. Save paths may use them too |
| `{profile_home}` | macOS: the emulator's own home folder, `home/` inside its install. When the config path uses it, Romora starts the emulator with `HOME` set to it, for emulators that keep their settings under `$HOME/Library/Application Support` (DuckStation, PCSX2). App bundles are never written into, since that would break their signature |

Unknown placeholders make the entry fail its check. Write booleans and numbers as TOML values
(`StartFullscreen = true`); for INI files they become `true`/`false` and digits.

### `[setup.sync]`: settings that follow the player

A list of config files whose portable settings (graphics options, enhancements, button
bindings) mean the same on every device. The field is part of the format and is checked, but
Romora has no settings sync now, so it neither reads nor writes these keys.

| Field | Required | Description |
| --- | --- | --- |
| `keys` | yes | Section (INI) or table path (TOML, JSON: parts joined with `.`, `""` for the top level) to a list of keys. `*` matches any run of characters (`PGXP*`, Qt's `resolution_factor*` also catches `resolution_factor\default`). In TOML and JSON a key holding a table syncs everything inside it |
| `format` | no | `ini`, `toml` or `json`. Left out: the setup's own `format`. RetroArch's `key = "value"` files are `ini` with the `""` section |
| `config` | no | The file per platform, as in `config`. Left out: the setup's own `config`. On `android` only `{shared}/...` is allowed (other apps' storage is out of reach) |

List only settings that mean the same on every device: never folders, the renderer or GPU,
window sizes or controller ids. Values Romora writes itself (`always`, `window`,
`achievements`) and any value that looks like a path are left out automatically. Check every
key against the program's own source.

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

Ports only link to the project's own releases. Never list a port whose download contains game
data (assets, music, textures) or a closed-source tool.

### `games`

Each port lists the game (or games) it is a port of. Romora uses this to show the port
on that game's page next to the emulators that can run it, and to pick the player's ROM
to set it up.

| Field | Required | Description |
| --- | --- | --- |
| `platform` | yes | RomM platform slug, e.g. `n64` |
| `title` | yes | Game title. Matched ignoring case, punctuation, accents, tags in brackets (`(USA)`, `[GZ2E01]`), a moved article (`Legend of Zelda, The`), `&`/`and` and Roman numerals (`src-tauri/src/titles.rs`); a longer title is another game |
| `aka` | no | The game's other names (regional titles like `Zelda no Densetsu: …`), matched like `title` |
| `sha1` | no | Accepted ROM hashes. When given, only matching ROMs qualify |
| `id` | no | For multi-game packs: the id the pack's profile starts this game by. Each game is shown on its own; they share one install |
| `args` | no | Extra launch arguments for this game of a pack |
| `cover` | no | `https://` picture for this game |
| `igdb` | no | The game's IGDB id. Finds the player's copy (RomM matches games to IGDB) whatever its title says |

## Emulator-only fields

| Field | Required | Description |
| --- | --- | --- |
| `systems` | yes* | RomM platform slugs this emulator runs, e.g. `["psx"]`. *A list that doesn't know may leave it out: another Addon's entry for the same project (Romora, ES-DE) fills it in, and an emulator no Addon gives consoles for is not offered |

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
