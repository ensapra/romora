# Catalog format

Romora learns about recomps and emulators from small TOML files in `catalog/`.
One file describes one recomp or one emulator. Adding a new one is a single pull request.

- Recomps go in `catalog/recomps/<id>.toml`
- Emulators go in `catalog/emulators/<id>.toml`

The file name (without `.toml`) must match `id`.

## Common fields

| Field | Required | Description |
| --- | --- | --- |
| `id` | yes | Lowercase, dash-separated, unique. Example: `zelda64recomp` |
| `name` | yes | Display name |
| `kind` | yes | `recomp` or `emulator` |
| `description` | no | One or two sentences |
| `homepage` | no | Project page |
| `license` | no | SPDX id of the project's license |

## `[source]`: where Romora downloads it from

Only GitHub releases are supported for now.

| Field | Required | Description |
| --- | --- | --- |
| `github` | yes | `owner/repo` |
| `prerelease` | no | Use pre-releases too. Default `false` |

## `[[builds]]`: one entry per platform

Each build says which file of the latest release to download for a platform. Romora asks
GitHub for the latest release when the player installs or updates, so the catalog never
pins versions.

| Field | Required | Description |
| --- | --- | --- |
| `platform` | yes | `windows-x86_64`, `linux-x86_64`, `linux-aarch64` or `android` |
| `asset` | yes | Regular expression matched against the release's file names. It must match exactly one file. Write it in single quotes, e.g. `'^app-[\d.]+-windows-x64\.zip$'` |
| `github` | no | A different `owner/repo` for this platform, when the project publishes each platform from its own repo |
| `executable` | no | File to run inside the download. Romora finds it when left out |
| `args` | no | Launch arguments. `{rom}` is replaced with the ROM path |

Run `node scripts/check-catalog.mjs` to check your patterns against GitHub before opening a
pull request. The same check runs on every pull request that touches `catalog/` and every week.

## `[[saves]]`: where game saves live (optional)

Used by save sync. Paths may use `{install}` (install folder), `{data}` (the platform's
user data folder) and `{rom_name}` (ROM file name without extension).

| Field | Required | Description |
| --- | --- | --- |
| `platform` | yes | Same values as in `[[builds]]`, or `*` for all |
| `path` | yes | Folder or file glob holding the saves |

## Recomp-only fields: `[[games]]`

Each recomp lists the game (or games) it is a port of. Romora uses this to show the recomp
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

See [`catalog/recomps/zelda64recomp.toml`](../catalog/recomps/zelda64recomp.toml) and
[`catalog/emulators/rpcs3.toml`](../catalog/emulators/rpcs3.toml) (one repo per platform).
