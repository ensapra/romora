# Handoff support

[Handoff](https://github.com/ensapra/handoff-spec) is an open, launcher-neutral format: a game or
emulator ships a `handoff.json` in its own build that says how to start it and which of its
own commands move files in (the game, BIOS, keys) and saves in and out. Commands only, never
paths, so it works the same on every platform, Android's private app storage included.

Romora reads Handoff draft 0.1 (`"handoff": 1`), including exit code `6` (busy) and the Android close notice. The code is in `src-tauri/src/handoff/`
(the format, commands, files and saves, all unit-tested) and `src-tauri/src/launcher/handoff.rs`
(where Play uses it). The Android side is `src-tauri/android/HandoffPlugin.kt`.

## Where Romora looks

| Build | Location |
| --- | --- |
| Windows, Linux, macOS folder or zip | `handoff.json` at the top of the install, or of its one wrapped folder |
| macOS `.app` | `Contents/Resources/handoff.json` |
| AppImage | the AppDir root (the AppImage is unpacked once, as for `recomplauncher.json`) |
| Installed Android app | `assets/handoff.json` inside its APK |

A file larger than 256 KiB, of another version, with a program outside the build (absolute,
`..`) or a command without its `{file}` is ignored (logged), and Romora plays the way the
Addon says. Unknown fields are ignored.

## What it changes

When the installed port or emulator has a usable `handoff.json` for this device, it wins piece
by piece over what its Addon says:

- **Launch.** `launch.program` (desktop) or the package (Android) starts with `launch.args`,
  the game's `games[].args`, `rom_args` for an emulator (else the game file alone), then the
  Game window setting's option (`fullscreen`, `borderless` falling back to `fullscreen`,
  `windowed`). `HANDOFF=1` is set (Android: boolean extra), `launch.env` is added except
  loader variables (`PATH`, `LD_PRELOAD`…). On Android an emulator gets `ACTION_VIEW` on a
  `content://` link to the game, a port its launcher activity; arguments go in the `args` extra.
  A port with a `handoff.json` no longer runs its `recomplauncher.json` setup.
- **Files.** Before Play (and from "Set up"), every `files` entry the game needs is found in the
  library: `game` is the game's ROM, `bios`/`firmware`/`key`/`other` a file in that console's
  BIOS folder (filled from RomM first when signed in). With `sha256`, only a matching file is
  used; without it, only when it is the single file with an accepted extension. Each is
  imported once (remembered per install by path, size and time; forgotten when it is uninstalled) with its `import` command,
  then `ready` runs: exit 5 stops Play and names what is missing.
- **Saves.** With `saves` (ports, or emulators with `per_game`), the game exports its saves
  into the game's save folder as `<entry id>.handoff.zip` (`<entry id>.<os>.handoff.zip`
  without `same_on_all`), and save sync carries that archive to and from RomM like any save.
  Before Play, an archive the game doesn't have yet (from another device) is checked (valid
  ZIP, relative names, at most 4000 files and 1 GiB) and imported, after the game's current
  saves are exported to `.romora/handoff-backups/` (last 10 kept). After Play it exports again
  (skipped when `saves.info` says nothing changed); an export with the same files is not a new
  save. A game installed again gets its saves again. When it made new saves before Romora's archive
  ever got in, both are kept and the player chooses. On a computer saves can outlive an
  uninstall, so there the game is asked first: only one that has none gets the archive straight away. Without per-game `saves`, the Addon's save rules still apply.
- **Android.** Commands go to the app's `handoff.action.COMMAND` activity with
  `startActivityForResult`, one file shared per command (read for imports, write for exports),
  the game file as the `rom` extra (read only). The player allows Romora once in the game.
  When the game has `"close_notice": true`, Romora passes it a `handoff_closed`
  `PendingIntent` (immutable, only reaching Romora's own unexported receiver) and exports its
  saves within about 10 seconds of the notice. Without it, or when the game is killed before it
  can send it, saves are exported once Romora is back in front and the save folder has been
  quiet for 45 seconds (the same quiet sync as other Android saves), on the next start, or
  before the next Play.
- **Busy.** A command answered `6` (Android `RESULT_FIRST_USER + 6`) means the game is still
  running, maybe in the background. It is never a failure: after a session the saves stay
  waiting and Romora asks again every minute (up to 30 minutes), then on the next start or
  Play. Before Play, a busy game stops the restore and the player is asked to close it first,
  so an older save never replaces a newer one.

## Not used yet

`settings` export/import, the `language` option (Romora has no language setting yet), and a
picker for several `games` in one release (the one whose name matches the game is used, else
the first). Neither has been run against a real game shipping `handoff.json` yet: the
behaviour is covered by unit tests with fake games.
