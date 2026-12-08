# Building an Addon

Romora has no catalog of its own. Everything the Store lists comes from **Addons**: small
packages that read a source (a launcher's public list, an API, a JSON file) and turn it into
entries Romora understands. Installing, checking downloads, launching, setting up emulators and
syncing saves stay in the app; an Addon only describes things.

Romora ships eight Addons, all on by default and all in [`addons/`](../addons). Five list
projects; three only fill in setup for projects the others list, and are hidden from Settings:

| Addon | Reads | Capabilities |
| --- | --- | --- |
| [Quiver](../addons/quiver) | Quiver's public API (`api.quiverlauncher.com/api/v1`) | catalog, releases |
| [RecompLauncher](../addons/recomplauncher) | `recomplauncher.com/pc-catalog.json` | catalog, profiles |
| [Scoop Emulators](../addons/scoop-emulators) | the [Scoop Emulators](https://github.com/borger/scoop-emulators) bucket (MIT): Windows emulators, each with its current download and SHA-256 | catalog, releases |
| [Obtainium Emulation Pack](../addons/obtainium-emulators) | the [Obtainium Emulation Pack](https://github.com/RJNY/Obtainium-Emulation-Pack) (public domain): Android emulators on GitHub, with package names and APK filters | catalog |
| [Romora emulators](../addons/romora-emulators) | its own `entries.json`: only emulators no other source lists yet (MAME4droid, Mesen, shadPS4, SkyEmu, Stella, Supermodel, Ymir), downloaded from their GitHub releases. An emulator leaves it once a source lists it | catalog |
| [ES-DE](../addons/es-de) | ES-DE's `es_systems.xml` and `es_find_rules.xml` (launch arguments, Android packages and intents) | profiles |
| [retrobios](../addons/retrobios) | its own `data.json`, built by `scripts/retrobios.py` from a pinned commit of [retrobios](https://github.com/Abdess/retrobios)' MIT metadata: known BIOS dumps (name, size, MD5) for 130 consoles, and verified BIOS places for emulators Emulator setup has no BIOS rules for. Information only: Romora never downloads BIOS files from it | profiles |
| [Emulator setup](../addons/emulator-setup) | its own `entries.json`: emulator settings, BIOS, saves and port save folders no source has | profiles |

**Use everything the source gives.** When you build or update an Addon, map every field the
source offers that Romora can use, not only the ones needed to list a project. Builds and
details for every platform the source names (Android included: APKs, package names, save
folders), save locations, launch details, pictures, ratings, dates, notes. Leave a field out
only when Romora has nowhere to put it yet, and say so in the script's comments so it can be
added later. When a source says something about Android, use it.

Players manage them in **Settings › Addons**: turn them on and off, order them, refresh, roll
back an update, remove, add one by address (the green **+**) and add any other Addon in this
repository from **More Addons**.

## Layout

```text
addons/my-addon/
  addon.json      the manifest
  catalog.rhai    optional: turns fetched data into entries
  releases.rhai   optional: turns a project's releases into downloads
  entries.json    optional: entries written by hand
```

One folder per Addon. Adding or removing one needs no rebuild: built-in Addons are bundled at
build time, the rest are installed into the app's data folder at runtime.

## `addon.json`

```json
{
  "$schema": "../schema/addon.schema.json",
  "api": 1,
  "id": "my-addon",
  "name": "My Addon",
  "version": "1.0.0",
  "description": "What it lists, in one sentence.",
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

The full schema is [`addons/schema/addon.schema.json`](../addons/schema/addon.schema.json).

| Field | Description |
| --- | --- |
| `api` | Addon interface version. This Romora reads `1`; an Addon for another interface is refused with a message, not loaded half-way |
| `id` | Lowercase, dash-separated, unique |
| `version` | Semver. Updates are only offered for a higher version |
| `requires.romora` | Semver range of Romora versions it works with. Out of range: listed with the reason, not run |
| `capabilities` | `catalog` (lists entries), `releases` (gives a project's downloads), `profiles` (carries setup, saves, BIOS or launch data for entries other Addons list). An Addon with `profiles` but not `catalog` never lists anything itself: its entries only fill in projects a listing Addon has |
| `hosts` | Every host the Addon's requests may reach. Anything else is refused. `https` only |
| `update` | Where a newer `addon.json` is published. Optional |
| `fields` | Settings the player fills in on the Addon's own page in Settings: `[{ "id", "label", "kind": "text" \| "url" \| "secret", "required" }]`. Scripts read them as `ctx.fields.<id>`; request and release addresses take `{field:<id>}` (URL-encoded). Secrets are kept in the system keychain and never shown again. **Check** on the page reads the catalog with them and says whether it worked |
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

`ctx` is `{ app_version, addon_version, api }`. Helpers:

| Function | Returns |
| --- | --- |
| `github_repo(url)` | `owner/repo` from a github.com or raw.githubusercontent.com address, else `""` |
| `glob_regex(glob)` | A file-name pattern as a regular expression |
| `iso_date(ms)` | `YYYY-MM-DD` from Unix milliseconds |
| `parse_json(text)` | JSON kept inside a string field, as a value; `()` when it isn't JSON |
| `console_slug(name)` | RomM platform slug for a console name (`Sony - PlayStation` → `psx`), else `""` |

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
  from another source of the same project, then from setup-only Addons (Emulator setup, ES-DE)
  in Addon order.

## Where each order lives

Every kind of thing is asked for in an order the player sets, first wins:

| Kind | Settings | Who is in it |
| --- | --- | --- |
| Ports, emulators | Store | Addons that list them, switched on |
| Games | Library | Game sources (folders, RomM). The same game (console and title) in two sources shows once, from the first |
| BIOS | Library | RomM (when signed in) and the BIOS folder. RomM first: its copy replaces a different one in the folder. Folder first: RomM only fills in missing files |
| Covers | Appearance | Beside the game file, RomM, libretro thumbnails (while its switch in Addons is on) |

RomM has its own Settings section for now (server, Connect and verify, Sync saves
automatically); it is not an Addon yet. The plan is to move it into an Addon SDK later.
- **Honest support.** Each source shows plainly whether Romora can install, launch, configure
  and sync saves for it. `unsupported` entries are listed with the reason and `manual_steps`.

## Fetching and failures

Romora fetches each Addon on launch when its `refresh_hours` have passed, and when the player
refreshes. It sends `If-None-Match` / `If-Modified-Since` where the server gave an ETag or
Last-Modified, caches every answer, and keeps using the last good list when a fetch, the
script or the data fails. The error shows on the Addon in Settings. One Addon failing never
stops the others.

## Installing, updating and removing

The green **+** next to the Addons heading takes:

- an `addon.json` address (`https://.../addon.json`),
- a GitHub repository or a folder in it (`owner/repo`, `owner/repo/path`, or its github.com address),
- or a local folder.

Romora shows the name, version, capabilities and the hosts it will read before adding it. Every
file is checked against `files`.

Addons update themselves. On launch and every 6 hours Romora reads each Addon's `update`
address and installs a higher version whose `requires.romora` matches, with the same file
checks as any install. Built-in Addons ship inside the app, so this is how a fix to one reaches
players without an app release. A new version that can't read its source leaves the old one in
place, and the failure shows on the Addon. There are no versions to pick: every Addon is
always the newest one that works.

**Remove** asks by itself: the first tap turns it red, the second removes. Installed games,
ports, emulators and saves stay; what only that Addon listed leaves the Store and stops getting
updates.

## Publishing

**More Addons** lists every folder in [`addons/`](../addons) on `main`, read live from GitHub:
each `addon.json` is fetched and checked, and one this Romora can't use is shown with the reason.
To publish yours, open a pull request adding its folder; once merged it shows up for everyone,
with no app release. An Addon hosted anywhere else can still be added by address.

## Testing

- `node scripts/addon-files.mjs --check addons/*/` checks the file hashes (CI runs it).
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
