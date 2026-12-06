# Setup and play validation

Use this checklist to establish which complete flows work on actual devices. Automated
checks cover individual components; they do not establish emulator compatibility or a
successful playthrough. No hardware or live-server results have been recorded here yet.

## First validation targets

| Target | What it exercises | Windows | Linux |
| --- | --- | --- | --- |
| mGBA / GBA | Local folder, no required BIOS, fullscreen launch, battery-save path | Pending | Pending |
| DuckStation / PlayStation | RomM download, BIOS recovery, controller setup, memory-card sync | Pending | Pending |
| Zelda 64: Recompiled / Majora's Mask | Native-port install, first-run ROM selection, remembered choice | Pending | Pending |

Use your own compatible game files. An emulator's catalog entry is not a guarantee that
every game or save format works. Verify each flow on Windows and Linux separately.

## Record each run

Record the Romora commit, OS/version, emulator or port version, controller model, game
edition/region, library source, and RomM version when used. Record pass/fail and the visible
error for each step below. Keep credentials and private server addresses out of reports.

## Local collection: mGBA

1. Choose a fresh Romora-managed emulator folder and a local ROM folder whose path includes
   spaces. Choose saves on this device in setup.
2. Find a GBA game using a controller, select mGBA and let Romora install it.
3. Launch and verify fullscreen, working controls and an in-game battery save.
4. Exit to Romora, launch again and load that save.
5. Play a second game, save, then return to the first. Confirm both saves remain separate.
6. Change an emulator preference, relaunch and check that it survives while the save path
   follows the selected game.
7. Disconnect the network and repeat launching the installed game and loading its save.

## RomM collection: DuckStation

1. Connect a RomM test library with a PlayStation game; enable save sync and choose
   DuckStation. Verify download progress and installation completion.
2. Start without its BIOS. Verify the message identifies the files and correct folder.
   Supply your own BIOS, or add it as firmware on your RomM server, and retry.
3. Verify fullscreen and controller input. Make an in-game save, exit and confirm that the
   memory-card file appears in the game's save folder and on RomM.
4. On a second test device with the same emulator/save format, launch the same game and
   confirm it loads that save. Save again and confirm the first device gets the update.
5. Select the **Ask** conflict policy. Change the same save independently on both devices.
   Verify launch stops with instructions to resolve the conflict in Saves. Resolve it,
   launch again and verify the chosen progress. Check the replaced copy's backup.
6. Make RomM unavailable. Verify the installed game still launches with a sync warning.
   Restore connectivity, sync manually and check the resulting save.
7. Exercise a short nonzero process exit with a controlled test fixture. Verify save
   collection still runs, the failure is shown and the launch slot is released for retry.
   Verify a collection error prevents uploading a stale save and produces a warning.

## Native port: Zelda 64: Recompiled

1. Find a compatible Majora's Mask ROM in the library and select Zelda 64: Recompiled from
   its ways to play. Verify both downloads finish if neither is installed locally.
2. Launch and follow the port's first-run ROM picker using the location Romora displays.
   Verify the game starts and accepts controller input.
3. Make an in-game save, exit, launch again and verify it loads in the port.
4. Check that Romora remembers the selected port. Switch to an available emulator, then
   back, and confirm each launch uses the intended program.
5. Record where this port actually stores its saves. Do not claim RomM save sync until the
   catalog routes those files into the synced folder or provides a working save bridge.
   Do not assume the port's saves can be loaded by an emulator.

## Automated checks

Run from the repository root:

```sh
npm run check
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

The Rust suite includes bundled-manifest checks, save-sync tests with a fake RomM,
launch argument/executable selection, save bridging, conflict handling, and emulator
configuration. The configuration regression checks mGBA, DuckStation and PCSX2 save paths
when switching games, including paths with spaces and preserved player preferences.

To check that the built-in Addons still read their sources, run
`cargo test --manifest-path src-tauri/Cargo.toml live_sources -- --ignored --nocapture` with
network access (the "Addons live check" workflow does this daily). This reads catalogs; it
does not install or play the projects.

## Expanding coverage

Promote a target from Pending only after recording the actual device run. Add further
emulators after the first three flows work. Android needs a separate device run covering
app installation, content-URI permissions, controller input, returning to Romora and saves;
desktop results do not establish Android support.
