# Catalog updates without reinstalling

The catalog (`catalog/`) is built into every release, and the app also downloads the latest
one, so new and updated ports and emulators reach players without a new release.

## How it gets published

1. A catalog change is checked on its pull request (`Catalog check`, plus the deep
   verification in CI) before it can merge.
2. On main, `Catalog check` runs again. Only when it passes does
   `.github/workflows/publish-catalog.yml` run: `scripts/catalog-bundle.mjs` packs every
   catalog file into one JSON bundle (`schema`, `generated` = commit time of the last
   catalog change, `entries` = each file's TOML), `tauri signer sign` signs it with the
   updater key (`TAURI_SIGNING_PRIVATE_KEY` secret), and the signed file goes to
   `catalog.signed.json` on the `catalog-data` branch. It is skipped when nothing changed or when
   the commit is older than what is published.
3. To publish by hand: Actions > Publish catalog > Run workflow (on main).

## What the app does (`src-tauri/src/catalog/live.rs`)

- On start it uses the last downloaded catalog if one is saved (checked again when read),
  else the built-in one.
- Then, and every 6 hours while open, it downloads the file (with `If-None-Match`, so an
  unchanged catalog costs one small request) and uses it only if:
  - the minisign signature matches the updater public key in `tauri.conf.json`,
  - `schema` is one this version reads (bump it only for changes old apps can't read; they
    keep their catalog and say a newer Romora is needed),
  - it is not older than the catalog in use.
- Entries this version can't parse, or whose `min_app` is newer than the app, are left out.
- A new catalog reloads the Store at once (`catalog-changed` event).
- Settings > Store shows when the catalog was updated, has **Update catalog now**, and a
  toggle for automatic updates (on by default).

## Adding fields old apps would ignore

Old apps skip fields they don't know. If a new field changes how an entry must be installed or
launched, give the entry `min_app = "<first version that reads it>"` so older apps hide it
instead of using it wrong.
