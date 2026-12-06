# Contributing to Romora

Thanks for helping. Most contributions are new ports and emulators, and those are one TOML
file each.

## Adding a port or emulator

1. Read [docs/catalog-format.md](docs/catalog-format.md) and copy a similar entry: an emulator
   from `catalog/emulators/`, a port from `catalog/ports/<console>/`.
2. Point it at the project's own GitHub (or Forgejo/Gitea) releases. Never link game data,
   BIOS or keys, closed-source tools, or installers (`*-setup.exe`): Romora runs programs
   straight from their folder.
3. List each release's files with `node scripts/release-assets.mjs owner/repo` and write an
   `asset` pattern per platform that matches exactly one of them.
4. Take launch arguments, `[setup]` config keys and save folders from the emulator's source
   code or a config file it wrote. A wrong key is silently ignored by most emulators.
5. Say where saves go for every build (`{saves}`, `[[saves]]`, or `saves_note`/`no_saves`).
6. Run the checks below, then open a pull request and fill in its checklist.

## Checks

| Run | What it proves |
| --- | --- |
| `node scripts/check-catalog.mjs` | Quick: right folder, every `asset` pattern matches one file of the latest release |
| `cargo test --manifest-path src-tauri/Cargo.toml catalog` | The entry parses, with no unknown or misspelled keys, and declares its saves |
| `CATALOG_VERIFY="catalog/…/<id>.toml" cargo test --manifest-path src-tauri/Cargo.toml --lib verify_catalog_entries -- --ignored --nocapture` | Downloads, unpacks, finds and starts the program for your system (optional; CI does it) |

You don't need to run the last one: CI installs every entry a pull request adds or changes
on Linux, Windows and macOS through the app's own code, checks Android APKs' app ids, and
won't let a failing entry merge. Every entry is verified again each day. Details:
[How entries are verified](docs/catalog-format.md#how-entries-are-verified).

## Code changes

The app is Tauri 2 with a Rust core (`src-tauri/`) and a Svelte + TypeScript UI (`src/`).
See [docs/TESTING.md](docs/TESTING.md) for the test suites. Keep changes small and focused,
and update the docs a change affects in the same pull request.
