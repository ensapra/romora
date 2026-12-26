# Romora features

Every feature asked for so far, where it stands, and how it is tested. Update this file in the same commit as the change. What is still to do is the checklist in [ROADMAP.md](ROADMAP.md).

**Status:** ✅ done · 🟡 partial · ⬜ todo
**Tests:** `unit` = Rust `cargo test` or `npm test` (UI logic, Vitest) · `ui` = Playwright UI test with the mock backend · `live` = against a real RomM server in Docker · `ci` = checked by a workflow · `preview` = checked by hand in the UI preview · `device` = needs a manual check on real hardware ([TESTING.md](TESTING.md)) · `—` = none yet

## Setup

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| Welcome in two steps: 1 use RomM or not (address and sign-in), 2 local folders for games, saves, BIOS, emulators and ports (Android: games and saves) | ✅ | ui | With RomM, saves sync with it; without, games are read from the games folder and saves stay on the device. Nothing in a chosen folder is moved or deleted |
| RomM address check (server probe) | ✅ | unit (URL normalising), live | |
| RomM sign-in (OAuth2 password grant, refresh) | ✅ | live (sign-in, wrong password, refresh) | Falls back if extra scopes are refused |
| Games folder in RomM's layout (`roms/<console>/`, `<console>/roms/`, a folder per console) or any other: sub-folders at any depth (up to 8), loosely named console folders (`romm_gba`, `GBA ROMs`), loose ROMs by file type | ✅ | unit | Console folders use RomM slugs or Batocera / RetroBat / ES-DE names (`megadrive`, `gc`, `Nintendo 64`), mapped with RomM's own tables (`scripts/sync-platforms.mjs`); a console named inside a longer folder name counts too. A folder is one multi-file game when its files are discs of one title or one `.m3u` (plus RomM extras like `dlc/`, `update/`); otherwise it groups games. Disc images and archives with no console folder are skipped (ambiguous). `bios/`, `saves/`, `media/`... are skipped. Shared by desktop and Android (`sources/layout.rs`). On Android the folder comes from the system picker (SAF), is scanned by metadata and each game is copied in before it starts; needs a device check |
| Multi-file games (a folder per game, as in RomM) | ✅ | unit | Launches the `.m3u`, else `.cue`/`.gdi`/`.chd`..., else the first file. Sub-folders such as `dlc`, `patch`, `manual` are left alone |
| Games folder is only read | ✅ | unit | Scanning, covers and play never rename, move, delete or add files in it. Emulators that keep saves next to the ROM (mGBA, melonDS) are the one exception, and only write their own save files |
| Folder game names without tags ("Super Mario World (USA) [!]" shows as "Super Mario World") and console display names | ✅ | unit | |
| Storage locations for games, saves, emulators, recomps (emulators and recomps desktop only) | ✅ | unit (config round trip), preview | Defaults under app data are listable on every supported platform. Desktop supports relocation; Android exposes games/saves defaults and SAF library selection, while app-managed storage relocation is unavailable |
| Changing a folder never deletes or replaces anything already there | ✅ | unit (merge, clash kept, checked copy, overlay, nesting) | Settings asks "Move files" or "Just switch". Moving merges into the new folder; a file that already exists there stays as it is and the old one stays put (listed). Across drives each file is copied and size-checked before the original goes. Setup uses chosen folders as they are |
| Change library / sign out from Settings | ✅ | ui | |

## Library and games

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| Load games from RomM (paged) | ✅ | live | |
| Multiple game sources (RomM servers and local folders) | ✅ | unit (ID routing, removal, token keys, redaction) | The first source keeps its game ids and is the one RomM save sync uses; added sources get their own ids, keychain entry, download folder and saves folder. One unavailable source does not hide the others. Removing a source keeps all its files |
| Artwork from RomM, cached | ✅ | — | |
| Artwork source order | ✅ | unit (source order, cache IDs, URLs) | Settings › Appearance. Provider caches are isolated; online artwork is on by default. |
| Artwork at the size each view needs, live refresh, clear artwork cache | ✅ | unit (cache clearing), ui (clear button) | Cards and lists ask RomM for its small thumbnail, the info panel for the large cover. Changing any artwork setting, a game's artwork or clearing the cache updates open views at once. Every web picture (Store icons, banners, screenshots, badges) is kept in the same cache through the `picture` scheme. Settings › Library › "Clear artwork cache" empties Romora's own cache only; covers you picked yourself stay |
| Artwork for folder games from libretro-thumbnails | ✅ | unit (URLs) | On by default (switched on once for installs that had it off): the libretro thumbnails switch in Settings › Addons; its place among cover sources is in Settings › Appearance. Matched by console and file name (No-Intro / Redump names work best), then by the game's own region, then other regions. Misses are remembered |
| PlayStation, PlayStation 2, GameCube and Wii covers by disc code | ✅ | unit (codes from names, ISO, CD and DVD CHD), live check | When the file name finds nothing: the code on the disc (ISO, BIN/CUE, CHD, RVZ, CISO) or in the file name gives the game's Redump name, from libretro's database (one list per console, kept in the cache folder). Games in an Android folder picked through the system are matched by the code in their file name only |
| Covers from SteamGridDB for games no other source has | ✅ | unit | Once the SteamGridDB Addon has its key; upright art, only for a single exact title match. Last, since it isn't per console |
| Box art from Wikipedia for games libretro lacks (new consoles such as Switch 2, new releases) | ✅ | unit (search answer saved), live check | Wikipedia Covers Addon, on by default, after libretro thumbnails. Searches by title and console only when a view gets that far; only an article about a game with the same title counts, and the one naming the console first wins (the 1998 game and its 2026 remake each get their own box). No key or setup |
| Emulator icons when Addons give none | ✅ | unit (places) | Android: the installed app's own icon, else the icon inside its downloaded APK. Then the built-in App icons Addon (switch in Settings › Addons): IzzyOnDroid and F-Droid by Android app id, then the GitHub avatar of an owner named after the project. Tried in turn when shown, kept in the cache folder |
| Async downloads with progress on the card | ✅ | ui, live (exact bytes, Range resume) | Click pauses or resumes; Cancel lives in the Downloads tab and the info panel |
| Not-downloaded games dimmed, in muted colours | ✅ | ui |  |
| Remove a game: its downloaded file (only with Settings › Library › Allow deleting local files, on by default with RomM, off without) and its port, or its emulator when no other game uses it; saves always stay | ✅ | ui | Enforced in the core (`remove_game`), not only by hiding buttons. Games from your own folders are never deleted |
| Game info panel (description, rating, hours, last played, latest save) | ✅ | ui, live | Opened with Options / Triangle / Y / X. The game's wide art is a banner along the top, up under the title bar, with the main action on it; ways to play and saves lie side by side right under it. Ports and emulators share the layout |
| Library consoles show the wide art of the game played last on them, in the console's colour | ✅ | ui | Drawn once at tile size, so 4K art never fills a handheld's memory. Without wide art, and in the Store, the tile is dark with a light in that colour |
| Picture slideshow on every game, port and emulator info page | ✅ | unit (README pictures, RomM screenshots) | Games: RomM's screenshots, then in-game and title pictures from covers Addons. Ports and emulators: Addons' `art.screenshots`, their GitHub README's pictures, a port's banner and its game's pictures. Fetched when first shown, kept in the cache folder |
| Choose the way to play before a game downloads (recommended preselected); the game and that recomp or emulator download together | ✅ | ui | Choice is remembered per game and can be changed in the game's info ("Use") |
| Play: launch the chosen (or best) recomp or emulator with the ROM | 🟡 | unit (args, executable pick, records), ui, device | Desktop: downloads anything missing, starts the program, waits for it to close. Needs a check on real hardware per emulator. Recomps without a ROM argument show where the ROM is the first time |
| Ports find the ROM by themselves on every platform: never ask the player to pick it | ⬜ | — | Pau 2026-12-04: everything should work with no manual configuration. Today Ship of Harkinian and 2 Ship 2 Harkinian get the ROM copied next to the program on Windows only; on Linux and macOS they, and every port without a ROM argument, ask for it on first start. Per port, find where it looks (its settings or data folder, a command-line argument, or the file it extracts assets from) and have Romora put or point the ROM there before launch, never inside a macOS .app |
| Ports with a `recomplauncher.json` profile: setup inputs, checks and extraction, preparation (first build), launch command, exit codes and a save archive synced like other saves | 🟡 | unit, `tests/recomp` fixtures | Desktop only. "Port setup" in the game's info runs it again. Supported fields and limits in [recomplauncher-support.md](recomplauncher-support.md); real-release checks in [play-validation.md](play-validation.md) |
| Play on Android: hand the game to the emulator app with an intent | 🟡 | unit (intent), device | Built (JNI, catalog `[builds.android]`). Azahar and Flycast have launch details; the ROM goes as a `content://` link. Returning to Romora is an inferred completion signal, not proof the external game exited; needs a device check |
| Android emulators install from Romora: the APK goes through the download queue (Downloads tab, SHA-256), then Android's install screen opens; Remove opens Android's uninstall screen | 🟡 | unit (installed check) | An emulator counts as installed when Android has its app, also from a store (catalog packages are listed under the manifest's `<queries>`). Needs a device check |
| Play time and last played tracked per game on this device | ✅ | unit | Merged with RomM's numbers in the info panel (larger wins). Sessions under 10 s don't count. Not reported back to RomM yet |
| Emulator save folders bridged to the game's save folder (`[[saves]]`) | 🟡 | unit | mGBA, melonDS (next to the ROM) and Snes9x on Windows so far. Others need their save folder pointed at `{saves}` (emulator auto-setup) |
| Resume where you left off | ⬜ | — | |
| Unpack 7z / tar downloads | ✅ | unit | Zip, 7z, tar, .tar.gz and .tar.xz, pure Rust; entries outside the folder are refused |

## Layout

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| R logo is the Play tab (ready games only) | ✅ | ui | Accent tile when active, sliding indicator |
| Library "Group by" (Settings › Library): Type (ROMs, emulators, ports, saves only), Console folders (default), State (ready to play / needs a way to play / not downloaded), A–Z split by letter, Last played (this week / this month / earlier / never) | ✅ | unit (`libraryGroups.test.ts`), ui | Synced with the other harmless prefs. Never by release year (Pau) |
| Library console folders: same tiles as the Store; a folder holds the console's games (ready first), then installed ports, then installed emulators, with a Store link for ports not installed | ✅ | ui | Emulators only join folders of consoles you have games for; other apps are listed below the folders. Back, Esc or B returns to the folders. Searching shows matches under their console |
| Installed recomps and emulators under "Ready to play" | ✅ | preview | |
| Storage bar (games, recomps and emulators, artwork, free space) | ✅ | preview | |
| Import a save file into a game (desktop): emulator saves take the game file's name, the save it replaces goes to the backups (beside it as `.bak` without RomM), then it syncs to RomM as the newest | ✅ | unit | `saves::import_save`. Android picker gives links, not paths: not yet |
| Use a port or emulator the player installed themselves (desktop, "Use your copy" in its info): only a record (`linked`) goes in Romora's folder, pointing at theirs; launch, setup and save locations (`{install}`) use their folder; never updated by Romora; Uninstall becomes Forget and leaves their folder alone | ✅ | unit | `apps::link_app`. The folder must hold its program (or a port's setup profile); Romora's own folders are refused |
| Saves in the game's info: every copy, backups per format, conflicts to settle | ✅ | ui | The Saves tab is gone. Backups can be restored; a restore is synced to RomM. Each save sent or brought shows in Downloads (kind "save") with Retry. RomM games with a save but not in the library show as "Save only" |
| Store tab: install / remove recomps and emulators | ✅ | ui | Installs go through the download queue. Unpacks zip, 7z and tar; AppImages made executable |
| Addons replace the catalog: Quiver, RecompLauncher, Scoop Emulators (Windows, SHA-256 checked) and Obtainium Emulation Pack (Android) list, Romora's own Addon, ES-DE and retrobios (BIOS checksums and places) fill in setup; libretro thumbnails, Wikipedia Covers and App icons give pictures; every Addon is shown, can be switched off, removed and added back (by address or from a file), on by default (libretro thumbnails off); fetched on launch and on their own interval, conditional requests, cached, last good list kept offline | 🟡 | unit (scripts against saved answers, failure isolation, sandbox), daily live check in CI | Live sources are only reached from GitHub Actions ([Addons live check](../.github/workflows/addons-live.yml)) ([docs/addons.md](addons.md)) |
| Settings › Addons: turn on/off, order, refresh, automatic updates with undo, tap-twice remove, add by address or folder after a preview (green +), every Addon in the repository listed live under More Addons | ✅ | unit, ui (settings) | |
| One project per repository across Addons, with every source shown, what Romora can do with each, and a choice of source to install from | ✅ | unit (merge), ui | Never merged by name; renames followed |
| Side-by-side versions of an emulator or port, stable / pre-release / nightly channels, pre-releases opt-in | 🟡 | unit | Computers only; Android keeps one version |
| Recomp and emulator updates install over their own folder, keeping what the program saved there; folders Romora didn't create are never written into | ✅ | unit (install folder) |  |
| Store: console filter; emulators shown as console tiles (Romora-drawn art), greyed out until an emulator for that console is installed; opening one lists its emulators | ✅ | ui | An emulator for several consoles is listed under each |
| Tab switch animation | ✅ | preview | |
| Global search from any tab: games, ports and emulators in one grouped list (only what this device can have) | ✅ | unit (`npm test`), preview | Header field, Ctrl+K / ⌘K or `/`, controller View / Create / − button. Forgiving matching: words in any order, one typo, initials ("oot", "sm64"), letters in order, accents ignored. Console names and aliases ("ps1", "mega drive") and catalog `aliases` ("soh", "citra") count. A game opens its info; a port or emulator opens its Store entry; "Show all" filters the Library or Store, shown in the header with a clear button |
| On-screen keyboard for search with a controller; Android soft keyboard otherwise | ✅ | preview | Shown when search opens from a controller. Y / △ / X deletes, Start jumps to results. Soft keyboard on Android needs a device check |
| On-screen keyboard for every text field with a controller (A on the field), with Shift for capitals and symbols | ✅ | ui | RomM address and sign-in, welcome, Settings fields |
| Built-in title bar on desktop (own minimise, maximise, close; drag anywhere in the header) | ✅ | preview | Native title bar off; double-click maximises. Windows 11 snap-layout flyout is not available with custom buttons |
| Dark (default) and light theme | ✅ | ui | Settings › Appearance |
| Settings as its own screen: side list of sections (Appearance, Library, RomM, Saves, Achievements, Store, Downloads, Addons, Sync, About, Report a bug), then each Addon's own page | ✅ | ui (incl. phone width) | One file per page (`features/settings/pages/`), every setting one card row. App version in the side list and About; on phones the list opens each page full screen |
| Grid: artwork shape, games per row 2–10, show name, show console | ✅ | ui (show name, kept after restart), preview | Default per app: 2 on Android, 3 on narrow screens, 6 on computers. Games per row is kept per device (not synced) |
| Android portrait and landscape | 🟡 | ui (phone width), device | Uses Tauri's default (rotates); needs a device check |
| Two screens (AYN Thor and similar): the picked game's art on one, Romora on the other; games open over the art | 🟡 | ui (which game shows, setting), emulator (placement), device | On by itself when the second screen is built in, with the art on Android's main screen (the Thor's top). Settings › Appearance › Two screens swaps them or turns it off. Shows a wallpaper, else a screenshot, else the cover. The session ends when nothing covers the art any more, so touching Romora during a game doesn't end it. Android 10 and newer. Needs a device check |

## Downloads

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| One download queue for games, recomps and emulators | ✅ | unit (scheduling) | 1–8 run at once (Settings › Downloads, default 2), the rest wait in order |
| Multi-step jobs: download, verify, unpack, install | ✅ | unit (verify, unpack) | Games: download, install. Apps: download, verify (GitHub's digest, when the release has one), unpack (zip), install. A failed or paused install never breaks the copy already installed |
| Resume after closing Romora mid download | ✅ | unit (local HTTP server: resume, changed file, server without ranges, cut connection) | HTTP Range + If-Range from the `.part` file. The queue is saved to `downloads.json` in the app data folder; unfinished jobs carry on at the next start, paused ones stay paused. Needs a check against a real RomM server |
| Pause, resume, cancel, retry; pause all / resume all | ✅ | preview | Cancel asks once and deletes the partial file |
| Downloads tab: per item progress, speed, time left, steps; total speed, time left and finish time | ✅ | preview | Count badge on the tab; icon only on phones. The speed panel shows only while something comes in; finished items are one line each, with Clear |
| SHA-256 check of recomps and emulators against GitHub's `digest` | ✅ | unit | Mismatch deletes the file and fails the job. Releases uploaded before GitHub added digests have none, so they are not checked |
| Shared HTTP client with connect and read timeouts | ✅ | — | `http.rs`; a stalled server fails the job instead of hanging (resume continues it) |
| Storage moves wait for running downloads | ✅ | — | Paused downloads move with their folder; the queue holds new starts until the move ends |
| Setting for downloads at once | ✅ | unit, ui | Settings › Downloads, 1–8 |
| Speed limit | ✅ | unit, ui | Settings › Downloads, total MB/s; empty = no limit |

## Controller

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| Everything works with the controller alone: spatial focus that keeps its row and column, LB/RB tabs, LT/RT jumps, held directions speed up | ✅ | unit (moves, pads), ui (pad-only run from welcome to play, every control on every screen reached) | Keyboard does the same (arrows, Enter, Esc, I, X, PageUp/PageDown, Shift + PageUp/PageDown) |
| Focus comes back where it was: per tab, after a dialog or a game's info, when a list changes | ✅ | ui | Never lost to the page; dialogs keep it inside |
| Button layout setting: Auto, Xbox, PlayStation, Switch | ✅ | unit, ui | Switch swaps confirm/back |
| Hints at the foot say what each button does on the focused item, in the glyphs of the pad in use | ✅ | ui | Keys for the keyboard; hidden with mouse or touch. Switches as soon as another input is used |
| X refreshes the tab and reconnects RomM (F5 or Ctrl+R on a keyboard) | ✅ | unit, ui | Same as the header's Refresh |
| Right stick scrolls long text and lists | ✅ | preview | |
| Controller vibration on a press and at the end of a list | 🟡 | — | Settings › Appearance, off by default. Needs a device check |
| Several controllers: the last one used drives the UI; plugged in or out at any time | ✅ | ui | |
| Input ignored while another window (a running game) is in front | ✅ | ui | |
| Android: back gesture and controller B stay in Romora; d-pad and A key copies ignored | 🟡 | ui (key copies), device | Needs a device check |

## Ports, emulators and ranking

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| Emulator setup from sources: launch commands and Android intents from ES-DE, known BIOS dumps (size + MD5) from retrobios, and Romora's own Addon for settings and save folders no source has (34 emulators, 21 ports); setup entries (`setup_only`) never list a project on their own | ✅ | unit (saved ES-DE and System.dat files), daily live check | ([fields](addon-entries.md)) |
| Android ports: Peanuts Native (Switch, listed by the Obtainium Emulation Pack) and Banana Native (Switch 2, listed by the Romora Addon) run your own dumps natively on Android; the Romora Addon gives their games and launch details. When a list files a project under the wrong kind (Peanuts as an emulator), the setup data's kind wins | ✅ | unit (saved Obtainium pack + Romora Addon) | Banana Native's maintainer hand-over may change its app id |
| Downloads resolved live from the Addon's releases or GitHub Releases, checked against the source's SHA-256 when it gives one | ✅ | unit | |
| RecompLauncher `recomplauncher.json` support | 🟡 | unit, device | Desktop setup and launch for supported profiles. See [RecompLauncher support](recomplauncher-support.md) |
| Handoff `handoff.json` support: launch (args, `rom_args`, Game window option), file and BIOS import with `sha256` and `ready`, two-way save sync with RomM through `saves.export`/`saves.import` (before the Addon's save rules), desktop and Android (`assets/handoff.json`, `handoff.action.COMMAND`, `handoff_closed` close notice syncs right away); busy (code 6) retried, never a failure | 🟡 | unit (fake games) | Not run with a real game shipping `handoff.json` yet. See [Handoff support](handoff-support.md) |
| Every option shown per game, ranked (suitable ports ahead of emulators; saves judged for the game's own console) | ✅ | unit | |
| One status icon per way to play: a tick when it installs, starts the game and syncs saves here, else its main problem; explained on hover, long press (touch) or, unless it is a plain tick, controller focus (under the row) | ✅ | unit, UI | |
| Game shortcuts for other front ends: `.lnk` (Windows), `.desktop` (Linux), `.romora` files opened with Romora (Android), one folder per console (ES-DE names); open games through Romora (single instance on desktop) | 🟡 | unit | Not tried with iiSU, ES-DE or Daijishō on a phone yet. See [Game shortcuts](shortcuts.md) |
| Ports open their own launcher (its settings can matter); "Skip to game" in the game's info (off by default, per game) hands the port the game so it starts straight in | ✅ | unit (arguments, Android extras) | Handoff launches are not changed yet |
| Dusklight saves on every platform: the memory card folder of the disc's region (`{disc_region}/Card A`, region read from the disc ID) in its default data folder (desktop: `--user-dir` in its install; Android: its own folder, through the save bridge), synced with RomM as one archive | 🟡 | unit (disc ID, region) | Needs a phone check |
| Wind Waker HD Recomp saves on every platform: its whole `save` folder, kept in the install on desktop (`--data-dir`) and in the app's own folder on Android (save bridge), synced with RomM as one archive. Saves from earlier installs are brought in once | 🟡 | unit (round trip, earlier saves) | Needs a computer and phone check. The port asks for the game once on each device. A save folder chosen in the port's own settings isn't synced |
| Saves collected from or restored to an emulator or port: a save a newer one replaces is backed up first as a new file (`.romora-backups` in the game's save folder), with or without RomM | 🟡 | unit | Not listed in game info yet |
| Store: ports (recomps, decomps and other native ports, all just "Port") grouped by game, with port art distinct from ROM art | ✅ | ui | One "Port" badge; how it was made isn't shown |
| Store, search, ways to play and the Library's "more ports in the Store" counts list only what this device can have: a build for its OS and architecture that Romora installs (or already installed). The most compatible entries rank first on every device: installs here, then saves sync, then Play starts the game, then setup; ratings after that | ✅ | unit (options), ui | A phone only sees ports and emulators with an Android release |
| Rows (ways to play, picker, search, Downloads) use a small square thumbnail. App details: Versions tagged Latest / Pre-release / Nightly; page clears the phone's navigation bar | ✅ | preview | |
| Android port saves: Addons give save folders in shared storage (`{storage}`, RecompLauncher `android_saves`); the whole folder syncs as one archive (`matching = "tree"`), read with "All files access" | 🟡 | unit (tree archive, bridge) | Needs a check on a phone with one of the ports that list it (e.g. Snap64) |
| Save bridge for Android apps (Settings › Store, on by default, Android 8 and newer): Romora adds a document provider only it can use to every port and emulator it installs, so saves in their own folders sync | 🟡 | unit (save folders), ci (every must-work app on an emulator: install, save round trip, update, start) | An app that can't be given one fails to install with the reason; it is never installed without. Needs a phone check. See [android-patching.md](android-patching.md) |
| A port or emulator installed from elsewhere is uninstalled before Romora installs or updates it: Romora says so before downloading, warns that its data goes, opens Android's uninstall screen and then carries on. Play works with the old copy either way | 🟡 | unit (when it applies), ui | Android refuses an update signed with another key. Needs a phone check |
| Saves left in the app container of the 0.1.2 betas are copied to each game's backups on the first start; what fails is tried again next start. Settings › Library shows the space it takes and clears it | 🟡 | unit (sample folders), ui | `launcher/container_rescue.rs`, to be dropped in a later version. Needs a phone check |
| Per-game save folders (`matching = "game_folders"`: PSP `SAVEDATA`, 3DS titles): a game's folders are the ones it wrote while it ran plus the ones it had, synced as one archive; `layout` shares that archive between an emulator and its libretro core; `find` locates a folder the player picks in the emulator (PPSSPP memory stick, Azahar user folder) by a marker file, and Play says which folder to pick until then. What such an app kept in its own folder before one was picked still counts, but only the folder the game wrote to in a session brings progress back. A new save that only goes to the backups is always told about. When the program has no save folder yet, Play says the save isn't in it; a save made there meanwhile is asked about like any other conflict, never put over the one Romora holds (`launcher/unplaced.rs`); `*` path segments for per-device folder names. `provider` reaches a save folder an Android app shares through the system file picker (Dolphin's Wii saves): allowed once, then kept in step through a private copy. RetroArch on Android also plays DS, PSP, 32X, SG-1000, Virtual Boy, Neo Geo Pocket Color, Atari 7800 and SuperGrafx | 🟡 | unit (game folders archive, find, wildcard, console locations) | Needs a phone check with PPSSPP, Azahar, Dolphin (Wii) and RetroArch (DS/PSP cores). Dolphin GameCube memory cards (shared by every game) are not split yet |
| Android saves sync quietly after play: a game's saves are marked waiting when it starts, so they sync straight away on the next app start even if Android closed Romora during play. While the game is open a "Playing …" notification keeps Romora running; with Usage access allowed, Romora sees the game leave the screen and syncs at once, without being opened. Otherwise, back in Romora, it waits until the save files stop changing (45 s), then collects and syncs them (RomM copy backed up first). Not done yet? It retries on the next app start and before the next Play, before another game starts in the same app (which starts even when they can't come back: Play says so) and before Romora uninstalls it; "Review saves" only shows when a sync fails | 🟡 | unit (save fingerprint, session claims) | Needs a check on a phone (e.g. SkyEmu or RetroArch GBA), with and without Usage access, and with Romora closed by Android during play |
| Sources' extra facts used: Android processor types and minimum Android version (hidden where they can't run), the APK signing key (other signers refused), IGDB ids (ports match your games whatever their title), ended/archived projects (ranked lower), AI use (tag; Settings › Store hides AI-generated ones) | ✅ | unit, ui (mock) | RecompLauncher and Quiver Addons |
| Port details: game name under the title opens every port of that game in the Store; "In your library" opens the game. Versions list shows a newer pre-release, the latest and the two before it, then "Show more" | ✅ | preview | |
| Store: consoles as tiles, greyed out until an emulator is installed; opening one lists its emulators | ✅ | ui | |
| Chip bars scroll sideways: wheel, drag, arrows, controller focus | ✅ | preview | Library and Store console bars |
| ~~Library sections jump bar~~ | Removed | | Pau 2026-12-07: lists just scroll, no letter or console chips |
| Thin themed scrollbars, no arrows, starting under the title bar | ✅ | preview | Chromium/WebKit pseudo-elements; thin fallback elsewhere |
| Install shown on the cover: red fills while the game downloads, green for the port or emulator, blue while setting up (BIOS, settings), with step and % | ✅ | preview | Stops on blue with a BIOS dialog when one is missing |
| Missing BIOS dialog: which files, where they go, open folder, check again, sign in to RomM again if the old sign-in can't read firmware | ✅ | preview | Backend by the emulator-setup work (`setup_game`, `missing_bios`) |
| BIOS location (folder or RomM firmware) in the welcome flow and Settings | ✅ | preview | Computers only; phones' emulator apps keep their own |
| Click a game that's set up to play it; otherwise (or right click / options button) open its options | ✅ | preview | |
| Game info cached (memory and disk) so the panel opens instantly and works offline, refreshed on open | ✅ | unit (file names), preview | |
| Console tiles (Store and Library) show RomM's own platform icons, looked up by RomM slug from a list `scripts/sync-platforms.mjs` generates; linked from GitHub at a pinned commit, credited in About; drawn shape offline or when RomM has none | ✅ | preview | |
| Store console folders only for consoles RomM presents (has an icon for); computers and phones always. Emulators for other consoles stay findable by search | ✅ | preview | `inRomm()` in `utils/consoles.ts` |
| One console name everywhere (Library folders, game cards, game info, search, Store): Romora's short curated names first, then RomM's; names RomM leaves blank are filled from its other metadata sources, never a bare slug | ✅ | preview | `consoleName()` in `utils/consoles.ts`; games are renamed once as they load (`api.listGames`) |
| Ports labelled just "Port"; recomp or decomp is said in the description | ✅ | preview | |
| Hide AI-generated ports and emulators (Settings › Store › What the Store shows) | ✅ | unit, ui | Uses what the source says ("Made with AI" in the details); ones you installed stay. Off by default, synced |
| Game and port/emulator info in one shared window: sticky header, Back strip, the list beside it as a rail, optional blurred banner wallpaper (Settings › Appearance) | ✅ | ui, preview | `InfoPane.svelte`; a style change applies to both |
| Install fill rises like liquid (wavy surface, fully visible up to 100%) with the circular ring recoloured per step | ✅ | preview | |
| Store Remove: one click, "Removing…" state, no double delete; clear message when Windows blocks it | ✅ | preview | |
| Library opens from the last RomM list: installed games show and play offline; RomM refreshes in the background | ✅ | unit (atomic save), ci | PR #23 |
| Download picker button says what it fetches ("Download game" or "Download game + ares") | ✅ | preview | |
| Settings: Library and saves on one page (source, saves sync, BIOS, all folders) | ✅ | preview | |
| Preferred recomps vs emulators setting | 🟡 | unit | Ranking done; Settings toggle ⬜ |
| Ways to play in the game info panel, with the sources' ratings | ✅ | ui | |
| Favourites without an account; own picks rank first | ✅ | unit, ui | Signed in: ★ synced via gist, starred repos count |
| Settings sync in a secret gist, optional passphrase encryption, per-key merge on sign-in | ✅ | unit, preview | Preferences only, never RomM sign-ins or paths ([docs/settings-sync.md](settings-sync.md)) |
| Emulator and port settings synced between devices (graphics, enhancements, bindings) | ✅ | unit | Keys declared per Addon entry (`setup.sync`); never folders, Romora's own values or device paths. DuckStation, PCSX2, PPSSPP, xemu, RetroArch (also Android), Azahar, melonDS, Dolphin, Ship of Harkinian, 2Ship, Starship ([docs/settings-sync.md](settings-sync.md)) |
| GitHub sign-in for favourites and settings sync (device flow) | 🟡 | ui (mock), device | Built; needs `ROMORA_GITHUB_CLIENT_ID` repo variable. Settings › Sync |

## Emulator auto-setup

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| Emulator settings written before each game, from catalog data (`[setup]`) | ✅ | unit | INI and TOML, edited in place. Folders Romora owns are rewritten every time; other defaults only when missing, so the player's changes stay ([entry fields](addon-entries.md)) |
| Portable mode on Windows, own config folders on Linux and macOS | ✅ | unit | Windows: marker file next to the program. Linux: `XDG_CONFIG_HOME`/`XDG_DATA_HOME` under `<emulators>/.profiles/<id>`. macOS: `HOME` under the same profile (DuckStation, PCSX2) |
| BIOS check per console, with a clear message and an "Open BIOS folder" button | ✅ | unit, preview | Files go in `<BIOS folder>/<console>` |
| BIOS, firmware and keys downloaded from RomM's firmware (every file for the console, SHA-1 checked) | ✅ | unit (checksum, token scopes), live | Old sign-ins without `firmware.read` are detected and asked to sign in again. Checked against a real RomM in CI |
| Keys copied where the emulator wants them (`[[bios]] place`) | ✅ | unit | Cemu keys.txt, Azahar aes_keys.txt, Flycast dc_boot/dc_flash |
| ares: Game Boy Advance BIOS passed on the command line, fullscreen | 🟡 | unit | Needs a check on real hardware |
| Saves straight into the game's synced save folder | ✅ | unit | DuckStation and PCSX2 memory cards, mGBA battery saves |
| Controller mapped and a menu combo (Back + Start) to quit | ✅ | — | DuckStation, PCSX2 (first controller as a DualShock). mGBA maps controllers itself |
| No first-run wizard or update prompts | ✅ | — | DuckStation, PCSX2, PPSSPP (Windows), xemu |
| Game window setting: fullscreen, borderless or windowed (computers only) | 🟡 | unit, UI | Settings > Library and saves. 13 emulators via launch options or config, and 18 ports by editing just their window key ([list](addon-entries.md#game-window)); Flycast, Snes9x, libultraship ports on Linux and the other ports start as before. Needs a check on real hardware |
| Set up so far | 🟡 | device | DuckStation, PCSX2, mGBA, PPSSPP (Windows, no save sync: its saves are folders), xemu (BIOS, flash and disk image; saves live on the disk image). Others start with their own defaults. Needs a check on real hardware |
| Android: ROM handed to emulator apps as a `content://` link | 🟡 | unit (intent) | Romora's FileProvider shares only the one ROM, with read and write access, so ROMs can stay in Romora's folders. Azahar and Flycast have launch details. Needs a device check |

## RetroAchievements

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| Optional RetroAchievements sign-in in Settings › Achievements (user name + web API key, checked against the profile) | ✅ | preview | Kept in its own file in the app's config folder (owner-only on Linux and Android), never in the synced settings or the gist. Sign out forgets it |
| Emulators signed in for the player before each game (catalog `[setup.achievements]`) | 🟡 | unit | Needs the password once: it is swapped for RetroAchievements' login token and not kept. DuckStation (token sealed the way it stores it), PCSX2 and PPSSPP (Windows). Others in the catalog have no RetroAchievements support or no auto-setup yet. Needs a check on real hardware |
| Game matched to its achievement set | ✅ | unit (hashes, titles, console list) | RomM's own match (`ra_id`) first, then the ROM's RetroAchievements hash (cartridge consoles: headers dropped, N64 byte order fixed, zips read), then the title. Disc consoles match by title for now. Console lists are cached for a week |
| Progress and recent unlocks in the game info panel, full list on demand, link to the game's page | ✅ | unit (parsing), preview | Points, hardcore unlocks, Mastered/Beaten award |
| After playing: "Achievement unlocked" note for what was earned in the session | ✅ | unit | Shown when the game closes, from the Web API |
| Hardcore mode setting, leaderboards | ⬜ | — | Emulators keep their own defaults (PPSSPP starts in hardcore) |

## Saves

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| Two-way sync with RomM (game saves only, matched by file name) | ✅ | unit (fake RomM), live (RomM 5.4.1) | Upload, overwrite, download and backups checked against a real RomM in CI. Saves live in `<saves>/<console>/<game>/`; files directly in that folder sync |
| One save per game: when two emulators write the same save in their own format (`.sav`, `.srm`, BizHawk `.SaveRAM`, `.dsv`), the newest is the one in use and synced; the older copy moves to the backups on this device (never deleted). Saves lists every copy with "In use", and "Use this save" switches to another one (RomM keeps all copies) | ✅ | unit (fake RomM) | Formats are not converted: switching emulator for a game starts from that emulator's own save unless they share a layout (see below) |
| Game info lists the game's saves (file, emulator, size, date) and backups; the save in use is outlined like the way to play, clicking another puts it in use; backups restore from there too | ✅ | ui | Same list style as Ways to play (`.choices` in app.css) |
| Save compatibility per way to play: "Your current save works here" / "Starts without your current save" in Ways to play and the download picker; emulators that keep the same layout (`raw` `.sav` / `.srm`) share one save, copied to the right name at start | ✅ | unit | From `save_formats` in the Emulator setup Addon: mGBA, RetroArch, SkyEmu, SameBoy, melonDS, Snes9x, BizHawk so far. BizHawk GBA saves are converted to and from the usual `.sav` (size from the ROM's save type); BizHawk DS saves already use the usual layout. N64 and other BizHawk consoles are not converted yet |
| Saves for folder games: kept in `<saves>/<console>/<game>/` on this device, or synced with RomM when the game is also on RomM | ✅ | unit (matching, folder names) | Same folder shape as RomM games, so a folder game and its RomM copy share saves |
| Emulators and recomps matched to games across console names (`psx` = `ps`, `genesis` = `genesis-slash-megadrive`) | ✅ | unit | Older RomM servers use the old slugs |
| Sync before play and after a confirmed desktop exit | ✅ | unit, device | On Android, close the external emulator and use "Sync now" for saves Romora can access |
| The player decides every save question (no silent rule) | ✅ | unit, ui | Before Play: RomM unreachable (try again / play with this device's save / stop), changed in both places (keep this device's / keep RomM's / stop), gone from RomM (upload again / keep only here). After play: upload failed (try again / later), conflicts (decide later). A RomM save with none here is just used. The copy not kept goes to Backups |
| Playthroughs: RomM 5.5+ save channels, one per game picked in its info, "default" otherwise | ✅ | unit, ui | Each upload is a new snapshot (RomM keeps every version). A device that moved the channel first is caught by RomM (kept as a branch). Switching first sends saves still waiting from the last game to the playthrough being left, then sets this device's save aside into Backups and brings the other playthrough's; a switch that fails leaves everything as it was. The port or emulator still holds the old playthrough's save, so the next start moves that into the game's backups (`left_saves.rs`) before the new one goes in; Romora stops and says so when it can't. A switch waits until saves still in an app are in. Older servers, games without a ROM file and games with several save files (other than a port's save ZIP with raw files beside it) keep plain saves |
| Download settings: downloads at the same time (1–8), total speed limit (MB/s), ports and emulators update themselves | ✅ | unit, ui | Settings › Downloads, kept by the core. Update by themselves: see Releases and updates |
| Order per kind: ports and emulators (Store), games and BIOS (Library), covers (Appearance) | ✅ | unit, ui | Replaces the global Addon order, the BIOS source choice and the artwork order list |
| RomM section: server, account, Connect and verify, Sync saves automatically | ✅ | ui | Its own Settings section, not an Addon (an Addon SDK later) |
| Backup before any save is replaced, always as a new file; the newest 10 per save file stay (Settings › Saves, 1–50) | ✅ | unit, live | RomM sync: `<saves>/.romora/backups/`; saves collected from or restored to an emulator or port: `.romora-backups/` in the game's save folder. Both move with the saves folder |
| Sign-in asks for save write access (`assets.write`) | ✅ | live | Accounts signed in before this need to sign in again once |

## Logs and bug reports

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| Log file, rotated at 1 MiB, three files kept (`romora.log`, `.1`, `.2`) in the app's log folder | ✅ | unit | Romora's lines from info up, other crates' from warn; panics, game launches and failures, failed commands and uncaught UI errors. Tokens and passwords are masked as lines are written |
| Settings › Report a bug: title, what happened, optional steps, include the log (on) | ✅ | preview | Also linked from About. Shows exactly what will be sent before anything leaves the device |
| Report scrubbing: RomM addresses and user names, tokens, passwords, API keys, emails, IP addresses, home and chosen folders, any address that isn't GitHub or libretro | ✅ | unit | System info: app version, OS and version, CPU type, library kind, save mode, installed recomps and emulators with versions. Applied again on send |
| Signed in with GitHub: filed as an issue on ensapra/romora with the `in-app report` label | 🟡 | unit (body, link) | The GitHub App needs **Issues: Read and write** and to be installed on the repo; until then Romora offers the browser. Labels from players without write access are added by the `issue-labels` workflow |
| Not signed in (or sending failed): GitHub's new-issue page opens filled in; the full report is copied and saved to Downloads (app data on Android) | ✅ | unit (link), preview | Uses the `in-app-report.md` issue template, which sets the label |

## Releases and updates

| Feature | Status | Tests | Notes |
| --- | --- | --- | --- |
| GitHub release, run by hand, with notes; keeps the newest 3 releases | ✅ | ci | Run by hand from Actions > Release |
| One file per platform (setup .exe, AppImage, Apple silicon and Intel .dmg, APK) + SHA256SUMS.txt | ✅ | ci | Signatures live inside latest.json |
| Port and emulator updates (`app_updates`): "Update" on the tile, "Update to X" in the info, the list with "Update all" in Downloads. With "Update automatically" on they install in the background (launch and every 6 h, desktop only, never while a game is open) and before a game starts, on Android through its install screen. Turned down or failed, the game starts with the version installed. An update asked for by Play doesn't wait behind other downloads. An update cancelled in Android's screen is never recorded as installed | ✅ | unit (release lists), ui | Compared by version however it is spelled, else by date; stays in the install's channel. Play waits up to 4 s for the answer; release lists are kept 5 min (Play) or 1 h. A version turned down stays listed but isn't installed by itself again. On Android Romora remembers which release it installed, for apps whose version name says nothing. A nightly that keeps one tag (`nightly`) is never seen as newer. Android's install screen needs a device check |
| Update checks at start and every 6 hours (setting, on by default) + "Check for updates" button | ✅ | — | Settings › Downloads |
| Desktop auto update (Windows, macOS, Linux): opt-in background download, installed on "Restart now" | ✅ | device | Tauri updater; signature checked from latest.json. Needs an end-to-end check across two versions |
| Android update: Romora downloads the new APK itself (GitHub SHA-256 and signing key checked), then opens Android's install screen ("Install"); optional background download | 🟡 | unit, device | `src-tauri/src/apk_update.rs` + `android/AppUpdatePlugin.kt`. Asks for "Install unknown apps" the first time. Android always asks the player to confirm. Works once releases are signed with the Romora key (secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`); an APK signed with another key is refused with a clear message. Needs a device check across two versions |
| macOS app (Apple silicon and Intel .dmg, in-app updates via .app.tar.gz) | 🟡 | ci | Ad-hoc signed, not notarized: first start needs Privacy & Security > Open Anyway. Notarization needs Pau's Apple Developer account (see README > Releasing). Needs a check on a real Mac |
| macOS emulators and ports: `.app` in zip, tar or `.dmg` (also a `.dmg` inside a zip), started through the bundle's program | 🟡 | unit | Every catalog entry whose latest release has a macOS file gets a `macos` build (universal or Intel via Rosetta) or `macos-aarch64`/`macos-x86_64` builds, checked against the live releases: 19 emulators and 42 ports on 2026-12-04. Not on macOS: Xenia Canary, Starship, Unleashed Recomp and others without macOS releases. RPCS3 left out for now (its Mac builds live in separate repos and ship as 7z, which loses the app's links). Auto-setup on macOS: DuckStation and PCSX2 only so far. Needs a check on a real Mac |
| Android release signing | ✅ | ci | Release APKs are signed with Romora's own key since v0.1.32 (repo secrets); older APKs were debug-signed, so those users reinstall once |
| CI: Windows, macOS, Linux tests, macOS app and Android build | ✅ | ci |
| CI: UI tests (Playwright), UI ↔ Rust command contract, live RomM tests in Docker | ✅ | ci | [TESTING.md](TESTING.md) also has the manual device checklist | |
| README banner and icon | ✅ | — | |
| UI preview page | ✅ | — | Mock backend, rebuilt after each UI change |
