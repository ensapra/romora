# Addons

Romora has no catalog and no picture sources of its own. Everything the Store lists, how
emulators get set up, and where covers and icons come from is given by **Addons**: small
packages that read a source (a launcher's public list, an API, a JSON file) and turn it into
data Romora understands. Installing, checking downloads, launching, setting up emulators and
syncing saves stay in the app; an Addon only describes things.

**The app names no Addon.** It knows only *capabilities* (`catalog`, `profiles`, `releases`,
`covers`, `icons`) and merges whatever Addons are installed. Every Addon is a self-contained
folder; nothing outside it refers to it. The defaults are ordinary Addons that a fresh install
puts in place ([`addons/defaults.json`](../addons/defaults.json) lists them, in the order they
start in). Every one shows in **Settings › Addons** with its description under its name, and
every one can be switched off, removed, and added back.

| Addon | Gives | Reads | Capabilities |
| --- | --- | --- | --- |
| [Romora](../addons/romora) | Romora's own hand-made data: how to set up emulators and ports no source describes (settings, launch details, BIOS places, save folders), and the few emulators and ports no other source lists yet (MAME4droid, Mesen, shadPS4, SkyEmu, Stella, Supermodel, Ymir, Banana Native, Longshot). An entry leaves its list once a source lists it | its own `entries.json` | catalog, profiles |
| [ES-DE](../addons/es-de) | Launch arguments, Android apps and intents | ES-DE's `es_systems.xml` and `es_find_rules.xml` | profiles |
| [Obtainium Emulation Pack](../addons/obtainium-emulators) | Android emulators on GitHub, with app ids and APK filters | the [Obtainium Emulation Pack](https://github.com/RJNY/Obtainium-Emulation-Pack) (public domain) | catalog |
| [Quiver](../addons/quiver) | Ports and emulators with verified releases | Quiver's public API (`api.quiverlauncher.com/api/v1`) | catalog, releases |
| [RecompLauncher](../addons/recomplauncher) | Recomps and native ports with their setup profiles | `recomplauncher.com/pc-catalog.json` | catalog, profiles |
| [retrobios](../addons/retrobios) | Known good BIOS dumps (name, size, MD5) for 130 consoles, and verified BIOS places for emulators the Romora Addon has no rules for. Information only: never downloads a BIOS | its own `data.json`, built by [`tools/build.py`](../addons/retrobios/tools/build.py) from a pinned commit of [retrobios](https://github.com/Abdess/retrobios)' MIT metadata | profiles |
| [Scoop Emulators](../addons/scoop-emulators) | Windows emulators, each with its current download and SHA-256 | the [Scoop Emulators](https://github.com/borger/scoop-emulators) bucket (MIT) | catalog, releases |
| [App icons](../addons/app-icons) | Icons for emulators whose list gives none | IzzyOnDroid and F-Droid by Android app id, else the avatar of the GitHub organisation named after the project | icons |
| [libretro thumbnails](../addons/libretro-thumbnails) | Box art and title screens for games, and for the games ports play. On by default, so games have covers without RomM | libretro's thumbnail server (and its GitHub copy), by console ([`systems.json`](../addons/libretro-thumbnails/systems.json), from RomM's table via `tools/systems.mjs`) and game name | covers |

**Use everything the source gives.** When you build or update an Addon, map every field the
source offers that Romora can use, not only the ones needed to list a project. Builds and
details for every platform the source names (Android included: APKs, package names, save
folders), save locations, launch details, pictures, ratings, dates, notes. Leave a field out
only when Romora has nowhere to put it yet, and say so in the script's comments so it can be
added later. When a source says something about Android, use it.

Players manage them in **Settings › Addons**: switch them on and off, refresh, roll back an
update, remove, and add one by address or from a file (**+ Add**), or any other Addon in this
repository from **More Addons**. The order in which they are asked lives where it matters:
ports and emulators in Settings › Store, covers in Appearance.

## The format

The Addon format is a set of [JSON Schemas](https://json-schema.org) (draft 2020-12), versioned
with the Addon interface (`api: 1` is `v1`), in [`addons/schema/v1/`](../addons/schema/v1):

| Schema | Describes |
| --- | --- |
| [`addon.schema.json`](../addons/schema/v1/addon.schema.json) | `addon.json`, the manifest |
| [`entry.schema.json`](../addons/schema/v1/entry.schema.json) | One port or emulator, as a catalog or profiles Addon gives it ([field guide](addon-entries.md)) |
| [`entries.schema.json`](../addons/schema/v1/entries.schema.json) | A catalog's `data` file or what its script returns: entries, or `{ entries, firmware }` |
| [`firmware.schema.json`](../addons/schema/v1/firmware.schema.json) | Known BIOS dumps per console |
| [`pictures.schema.json`](../addons/schema/v1/pictures.schema.json) | What `covers` and `icons` scripts get and return |
| [`defaults.schema.json`](../addons/schema/v1/defaults.schema.json) | `addons/defaults.json` |
| [`common.schema.json`](../addons/schema/v1/common.schema.json) | Shared shapes: ids, versions, https addresses, consoles, platforms, per-platform tables |

Each has a stable `$id` (`https://raw.githubusercontent.com/ensapra/romora/main/addons/schema/v1/…`).
Put `"$schema"` with that address (or the relative path) at the top of `addon.json` and editors
check and complete it as you type. `npm run check:addons` checks every Addon here against the
schemas, and CI runs it. A future `api: 2` gets its own `v2/` folder; `v1` doesn't change in
ways that break Addons written for it.

## Make your own Addon

1. **Copy the template.** [`docs/addon-template/`](addon-template) is a working catalog Addon:
   `addon.json` and a `catalog.rhai` that turns a JSON list into entries. Rename the folder and
   set `id`, `name`, `description` (one or two sentences; players see it under the name),
   `author`, `homepage` and `license`.
2. **Say what it gives.** Pick its `capabilities` and fill in the matching section:
   `catalog` (it lists ports or emulators), `profiles` (it adds setup to projects others list),
   `releases` (it knows a project's downloads better than its forge), `covers` (it says where
   game pictures are) or `icons` (it says where app icons are). One Addon can have several.
3. **List its hosts.** Every host its requests and picture addresses reach goes in `hosts`.
   Anything else is refused, redirects included.
4. **Write the data or the script.** Hand-made data goes in a file named by `catalog.data`;
   data read from a source goes through a [Rhai](https://rhai.rs) script (see [Scripts](#scripts)).
   Entries follow [`entry.schema.json`](../addons/schema/v1/entry.schema.json); the field guide is
   [addon-entries.md](addon-entries.md).
5. **Hash the files.** `node scripts/addon-files.mjs path/to/my-addon` writes the SHA-256 of
   every file into `files` and, when they changed, raises the patch `version` (players get a
   new list only from a newer version). Run it after every change. A `tools/` folder (scripts that build
   the Addon's data) is not part of the Addon and isn't hashed or shipped.
6. **Check it.** `node scripts/check-addons.mjs path/to/my-addon` checks it against the schemas.
   In Romora, **Settings › Addons › + Add › From a file** installs it from your folder (its
   `addon.json`, or a `.zip` of the folder), shows what it reads, and **Check** on its page runs
   it.
7. **Publish it.** Put the folder in any repository: players add it by address (`owner/repo`,
   a folder in it, or the `addon.json` link). To offer it in **More Addons** for everyone, open
   a pull request adding it to [`addons/`](../addons). Set `update` to where its newest
   `addon.json` lives, and raise `version` with each change: Romora updates it by itself.

## Layout

```text
my-addon/
  addon.json      the manifest (addon.schema.json)
  catalog.rhai    optional: turns fetched data into entries
  releases.rhai   optional: turns a project's releases into downloads
  covers.rhai     optional: says where game pictures are
  icons.rhai      optional: says where app icons are
  entries.json    optional: entries written by hand (entries.schema.json)
  tools/          optional: scripts that build its data; not part of the Addon
```

One folder per Addon, and nothing about it anywhere else. The defaults are bundled at build
time from the folders `addons/defaults.json` names; any other Addon is installed into the app's
data folder at runtime.

## `addon.json`

```json
{
  "$schema": "https://raw.githubusercontent.com/ensapra/romora/main/addons/schema/v1/addon.schema.json",
  "api": 1,
  "id": "my-addon",
  "name": "My Addon",
  "version": "1.0.0",
  "description": "What it gives, in one or two sentences.",
  "author": "You",
  "homepage": "https://example.org",
  "license": "MIT",
  "requires": { "romora": ">=0.1.0" },
  "capabilities": ["catalog"],
  "hosts": ["example.org"],
  "update": "https://raw.githubusercontent.com/you/my-addon/main/addon.json",
  "files": { "catalog.rhai": "<sha256>" },
  "catalog": {
    "refresh_hours": 12,
    "requests": [{ "id": "list", "urls": ["https://example.org/list.json"] }],
    "script": "catalog.rhai"
  }
}
```

| Field | Description |
| --- | --- |
| `api` | Addon interface version. This Romora reads `1`; an Addon for another interface is refused with a message, not loaded half-way |
| `id` | Lowercase, dash-separated, unique |
| `version` | Semver. Updates are only taken for a higher version |
| `description` | Shown under the name in Settings › Addons |
| `requires.romora` | Semver range of Romora versions it works with. Out of range: listed with the reason, not run |
| `capabilities` | `catalog` (lists entries), `profiles` (carries setup, saves, BIOS or launch data for entries), `releases` (gives a project's downloads), `covers` (where game pictures are), `icons` (where app icons are). An Addon with `profiles` but not `catalog` never lists anything itself: its entries only fill in projects a listing Addon has. In a `catalog` Addon, an entry with `"setup_only": true` does the same |
| `hosts` | Every host the Addon's requests and picture addresses may reach. Anything else is refused. `https` only |
| `update` | Where a newer `addon.json` is published. Optional |
| `fields` | Settings the player fills in on the Addon's own page in Settings: `[{ "id", "label", "kind": "text" \| "url" \| "secret", "required" }]`. Scripts read them as `ctx.fields.<id>`; request and release addresses take `{field:<id>}` (URL-encoded). Secrets are kept in the system keychain and never shown again. **Check** on the page reads the catalog with them and says whether it worked |
| `starts_off` | A default Addon that starts switched off |
| `switch_on_once` | A default Addon that used to start off and now starts on: Romora switches it on once for players who still have it off (libretro thumbnails, so games have covers without RomM) |
| `replaces` | Ids of older Addons this one takes the place of. Installing it removes them and puts it where the first stood in the player's order (the Romora Addon replaced `emulator-setup`, `romora-emulators` and the older `romora-profiles`, so players who installed any of them end up with just the one Romora Addon) |
| `legacy_switch` | A Romora setting that switched this feature before it was an Addon; on first install the Addon starts on or off as that setting was |
| `files` | SHA-256 of every other file in the folder. A file that doesn't match is refused, at install and at load. Generate with `node scripts/addon-files.mjs addons/my-addon/` |

### `catalog`

| Field | Description |
| --- | --- |
| `refresh_hours` | How often Romora fetches again (default 24). Players can refresh any time |
| `requests` | What to fetch: `id`, `urls` (the first that answers wins, later ones are mirrors), `format` (`json`, default; `zip`: a zip of JSON files read as a map of path to content; `xml`: each element as `{ tag, attrs, text, children }`; `text`: the body as a string) and `pages` for paged APIs: `param` (query parameter to send the cursor in), `next` (field holding the next cursor), `items` (field holding the page's items), `max` (page limit) |
| `data` | A file of entries in the Addon folder, used as is |
| `script` | A script whose `catalog(responses, ctx)` returns the entries |

### `releases`

For sources that know a project's downloads better than its GitHub releases (verified files,
checksums, their own mirrors). Without it Romora reads the project's GitHub or forge releases.

| Field | Description |
| --- | --- |
| `urls` | Where to fetch, with `{source_id}` for the entry's id in this Addon and `{repo}` for `owner/repo` |
| `script` | Its `releases(response, entry, ctx)` returns the releases |
| `profile` | Optional URL of a `recomplauncher.json`-style profile for the entry |

## Scripts

Scripts are [Rhai](https://rhai.rs), run in a sandbox. A script only turns data into data: it
can't read files, reach the network, load modules or `eval`, and its operations, sizes and time
(20 s) are capped. Romora does the fetching, from the hosts the manifest lists.

`ctx` is `{ app_version, addon_version, api, fields }`. Helpers:

| Function | Returns |
| --- | --- |
| `github_repo(url)` | `owner/repo` from a github.com or raw.githubusercontent.com address, else `""` |
| `glob_regex(glob)` | A file-name pattern as a regular expression |
| `iso_date(ms)` | `YYYY-MM-DD` from Unix milliseconds |
| `parse_json(text)` | JSON kept inside a string field, as a value; `()` when it isn't JSON |
| `console_slug(name)` | RomM platform slug for a console name (`Sony - PlayStation` → `psx`), else `""` |
| `url_encode(text)` | Text made safe for one part of an address (`%20` for a space) |
| `strip_accents(text)` | Latin letters without accents (`Pokémon` → `Pokemon`) |
| `same_title(a, b)` | Whether two titles name the same game, by Romora's one rule (tags in brackets, punctuation, a moved article, accents and Roman numerals don't count) |

`catalog(responses, ctx)` gets a map of request id to its JSON (paged requests come as one
array) and returns an array of [entries](addon-entries.md), or
`#{ entries: [...], firmware: #{ <console slug>: [#{ name, size, md5 }] } }` to also give the
known BIOS dumps per console. Leave out what you don't understand
rather than guessing; an entry without `source.repo` is dropped.

`releases(response, entry, ctx)` returns an array of
`{ version, channel, published, assets: [{ name, url, size, sha256, platform }] }`, newest
first. `channel` is `stable`, `prerelease` or `nightly`; `published` is Unix seconds; `platform`
is a Romora platform id (`windows-x86_64`, `linux-x86_64`, `android`, `macos`, ...) when the
source says. Files with a `sha256` are checked after download.

`package` is a reserved word in Rhai: quote it in map literals (`#{ "package": p }`).

## How entries become the Store

- **One project per repo.** Entries from several Addons with the same `source.repo` (case
  ignored, following `renamed_from`) are one project, never merged by name. Its id is
  `owner--repo`, or `host--owner--repo` off GitHub. An Android app off any forge (a download
  page, an app store) is known by its Android app id and joins the project another Addon
  lists with that app id. A game, a project and an installed build are separate identities.
- **Sources stay visible.** A project's page lists every Addon that has it and what each can
  do. The player can pick which one to install from; otherwise the one with the most support
  wins, then the player's order for that kind: Settings › Store has one list for ports and one
  for emulators.
- **Gaps are filled.** Setup, saves, BIOS and launch data missing from the chosen source come
  from another source of the same project, then from setup Addons and `setup_only` entries
  (Romora, ES-DE, retrobios, …) in Addon order. Each piece (launch arguments, Android intent,
  config, save folders, BIOS places, consoles) comes from the first Addon that has it; when no
  installed Addon has a piece, that piece just isn't set up automatically.
- **Setup knows the kind.** When setup data names a project as one kind (a port) and the lists
  only name it as another (an emulator), the setup's kind wins.

## Where each order lives

Every kind of thing is asked for in an order the player sets, first wins:

| Kind | Settings | Who is in it |
| --- | --- | --- |
| Ports, emulators | Store | Addons that list them, switched on |
| Games | Library | Game sources (folders, RomM). The same game (console and title) in two sources shows once, from the first |
| BIOS | Library | RomM (when signed in) and the BIOS folder. RomM first: its copy replaces a different one in the folder. Folder first: RomM only fills in missing files |
| Covers | Appearance | RomM, and online covers from the `covers` Addons switched on (in Addon order), then SteamGridDB once its key is set |

RomM has its own Settings section for now (server, Connect and verify, Sync saves
automatically); it is not an Addon yet. The plan is to move it into an Addon SDK later.
- **Honest support.** Each source shows plainly whether Romora can install, launch, configure
  and sync saves for it. `unsupported` entries are listed with the reason and `manual_steps`.

## Pictures: `covers` and `icons`

```json
"capabilities": ["covers"],
"hosts": ["thumbnails.example.org"],
"covers": { "script": "covers.rhai", "data": "systems.json" }
```

`covers(game, data)` gets `#{ console, console_name, names, title, kind }`: the console (RomM slug) and its full name (`Nintendo Switch 2`), the
game's dump file names to try (best first; empty when only a title is known, as for the game a
port plays, or once the names found nothing), the title, and `kind`: `"boxart"`, `"title"` (a wide title screen) or `"snap"` (a
picture of the game being played, for the info page's slideshow). PlayStation, PlayStation 2,
GameCube and Wii games are also asked for by the name their disc's code has in libretro's
database, when the file name finds nothing. `icons(app,
data)` gets `#{ id, name, kind, repo, forge, android_package }`. `data` is the parsed JSON file
named by `data`, or `()`. Both return an array of `https` addresses to try, best first; any not
on the Addon's `hosts` is dropped. Romora fetches them when a picture is shown, keeps game
covers in its cache and nothing else. Shapes: [`pictures.schema.json`](../addons/schema/v1/pictures.schema.json).

**Searched sources.** When a source must be searched before its picture is known (a wiki, a
game database), `covers` returns `#{ search: "https://…" }` in the list instead of an address,
and the script defines `pick(answer, game, data)`. Romora only searches when a view gets that
far down the list (two searches at a time, across all Addons), passes the JSON answer to `pick`
with the same `game`, and tries the addresses `pick` returns, best first. A miss is remembered
for a while like any other. Only answer for games you can tell apart: check the title with
`same_title` and leave out results you aren't sure of, since a wrong cover is worse than none.

**Info page slideshow.** Every info page (game, port, emulator) shows a slideshow of pictures,
fetched when first shown and kept in the app's cache folder: for a game, RomM's screenshots, then `snap` and `title`
pictures from `covers` Addons; for a port or emulator, the entry's `art.screenshots` (every
source's, added up), the pictures in its GitHub README (badges, logos and icons left out), and
for a port its `art.hero` and its game's `snap` and `title` pictures. A source that has
screenshots should give them in `art.screenshots`.

## Fetching and failures

Romora fetches each Addon on launch when its `refresh_hours` have passed, and when the player
refreshes. It sends `If-None-Match` / `If-Modified-Since` where the server gave an ETag or
Last-Modified, caches every answer, and keeps using the last good list when a fetch, the
script or the data fails. The error shows on the Addon in Settings. One Addon failing never
stops the others.

## Installing, updating and removing

**+ Add** next to the Addons heading takes:

- an `addon.json` address (`https://.../addon.json`),
- a GitHub repository or a folder in it (`owner/repo`, `owner/repo/path`, or its github.com address),
- or, on computers, **From a file**: an Addon's `addon.json` (its files beside it) or a `.zip` of its folder.

Romora shows the name, version, capabilities and the hosts it will read before adding it. Every
file is checked against `files`.

Addons update themselves. On launch and every 6 hours Romora reads each Addon's `update`
address and installs a higher version whose `requires.romora` matches, with the same file
checks as any install. Built-in Addons ship inside the app, so this is how a fix to one reaches
players without an app release. A new version that can't read its source leaves the old one in
place, and the failure shows on the Addon. There are no versions to pick: every Addon is
always the newest one that works.

**Remove** asks by itself: the first tap turns it red, the second removes. Any Addon can be
removed, the defaults included; a removed default isn't put back by updates and can be added
again from **More Addons**. Installed games, ports, emulators, saves and the setup already
written stay. What the Addon gave stops: what only it listed leaves the Store and stops getting
updates, setup only it had isn't done for new installs, and pictures only it found stop showing.

## Publishing

**More Addons** lists every folder in [`addons/`](../addons) on `main`, read live from GitHub:
each `addon.json` is fetched and checked, and one this Romora can't use is shown with the reason.
To publish yours, open a pull request adding its folder; once merged it shows up for everyone,
with no app release. An Addon hosted anywhere else can still be added by address.

## Testing

- `node scripts/addon-files.mjs --check addons/*/` checks the file hashes (CI runs it).
- `npm run check:addons` checks every Addon against the schemas (part of `npm test`).
- `cargo test addons` runs the scripts against saved answers in `src-tauri/src/addons/testdata/`.
- `cargo test live_sources -- --ignored` runs the built-in Addons against their real sources.
  The [Addons live check](../.github/workflows/addons-live.yml) runs it daily and on pull
  requests that touch `addons/`, and keeps an issue open while one fails.

## Limits

- GitLab projects are listed, but their releases are not read yet.
- RecompLauncher's list is its launcher's own data, not a documented interface; the script
  reads it defensively. Its documented `recomplauncher.json` is read from each release.
- Quiver sends no ETag, so it is fetched in full on each refresh.
- Scoop keeps only each emulator's current Windows download, so Scoop Emulators offers no older
  versions; downloads Scoop renames to unpack (`#/`) are listed as not installable.
- The Obtainium Emulation Pack lists only GitHub-hosted apps here; apps it finds on web pages
  (Dolphin, PPSSPP, RetroArch for Android) are left out.
- Android keeps one version of an app; side-by-side versions are for computers.

### Home wallpaper providers

The `wallpapers` capability is separate from `covers`: Home uses landscape artwork, never box
art or gameplay screenshots. The built-in authenticated adapters are selected with
`"wallpapers": { "provider": "steamgriddb" }` (or `igdb`, `screenscraper`). Their addon manifests
live in the matching folders under `addons/` and declare the permitted API and image hosts.

Set up each source in **Settings › Addons** (or its own settings page):

| Source | Artwork | Required secret fields |
| --- | --- | --- |
| SteamGridDB | Static heroes; also upright covers for games no `covers` Addon has a picture for | `api-key` ([get a key](https://www.steamgriddb.com/profile/preferences/api)) |
| IGDB | Landscape `artworks`, not `screenshots` | `client-id`, `client-secret` from a [Twitch application](https://api-docs.igdb.com/#account-creation) |
| ScreenScraper | `fanart` | `dev-id`, `dev-password`, `username`, `password` ([developer API access](https://www.screenscraper.fr/webapi2.php)) |

Credentials stay in the system keychain; the UI receives only whether they are set. **Check**
contacts the source to validate access. Enabling a source without its credentials makes no
requests. Reorder sources in **Settings › Appearance › Home wallpaper**; defaults are
SteamGridDB, IGDB, then ScreenScraper. These are Romora's own connections; configuration in a
RomM server is not automatically copied to Romora.

Each lookup is lazy: a source is contacted only when its wallpaper is needed. The picture
cache keeps successful images for offline use and does not remember network/authentication
failures as missing artwork. Unknown or ambiguous game matches are skipped. IGDB uses the
library's game ID where available, otherwise title and platform; ScreenScraper matches title
and platform; SteamGridDB requires a unique exact title. Missing artwork falls back to a gradient.

Run provider fixtures without desktop dependencies with
`cargo test --manifest-path tests/artwork/Cargo.toml`. These tests use dummy credentials and
local fixtures; validating real accounts still requires credentials in the app.
