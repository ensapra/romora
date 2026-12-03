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
| `executable` | no | File to run inside the download. Romora finds it when left out (the program whose name best matches the id and name, skipping uninstallers and updaters) |
| `args` | no | Launch arguments. `{rom}` is the ROM path, `{saves}` the game's save folder (synced with RomM) and `{install}` the install folder. Emulators get `["{rom}"]` when left out, recomps get none |
| `rom_beside_executable` | no | `true` copies the player's ROM next to the program before launch, for recomps that look for it there |
| `[builds.android]` | android only | How to hand a game to the emulator app, see below |

### `[builds.android]`: starting an Android emulator app

| Field | Required | Description |
| --- | --- | --- |
| `package` | yes | Application id, e.g. `org.ppsspp.ppsspp` |
| `activity` | no | Activity to open, e.g. `.PpssppActivity`. Android picks the app's handler when left out |
| `action` | no | Intent action. Default `android.intent.action.VIEW` |
| `data` | no | Intent data. Default `{rom}`; `""` for none |
| `extras` | no | String extras, e.g. `{ ROM = "{rom}", LIBRETRO = "/data/data/com.retroarch/cores/x_libretro_android.so" }` |

Run `node scripts/check-catalog.mjs` to check your patterns against GitHub before opening a
pull request. The same check runs on every pull request that touches `catalog/` and every week.

## `[[saves]]`: where game saves live (optional)

Where the emulator writes in-game saves, when it can't be told to use `{saves}`. Before a
game starts Romora copies its synced saves there, and after it closes copies them back and
syncs them with RomM. Files named `<ROM name>.<save extension>` (`.sav`, `.srm`, `.mcd`, …)
are moved; save states are not.

| Field | Required | Description |
| --- | --- | --- |
| `platform` | yes | Same values as in `[[builds]]`, or `*` for all |
| `path` | yes | Folder holding the saves. May use `{install}` (install folder) and `{rom_dir}` (the ROM's folder). `{data}` is not supported yet |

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
