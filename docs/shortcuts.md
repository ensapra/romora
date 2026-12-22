# Game shortcuts for other front ends

Romora can make a shortcut for each game on this device, so another front end (iiSU, ES-DE,
Daijishō, Playnite, LaunchBox, the Start menu) can list your games and start them. Every
shortcut starts the game **through Romora**, so the usual Play flow still runs: the right port or
emulator, its setup, and save sync with RomM before and after the game.

- **Make them all:** Settings › Library › Game shortcuts › Make (one per game on this device).
- **Make one:** a game's info › Shortcut. On Windows and Linux it goes straight on the Desktop
  (no console folder); on Android it goes in the Shortcuts folder like the rest.
- **Where:** the Shortcuts folder (Settings › Library › Storage). Defaults: the Desktop itself on
  Windows and Linux, `Romora/Shortcuts` in shared storage on Android (needs "All files access").

On the Desktop the shortcuts sit side by side, ready to double-click. In any other Shortcuts
folder there is one folder per console, named the way ES-DE names its systems (`snes`, `gba`,
`psx`, `gc`, `n3ds`...), so front ends that scan ROM folders by console find them:

| Device  | File               | What it is                                                         |
|---------|--------------------|--------------------------------------------------------------------|
| Windows | `<Game>.lnk`       | A normal shortcut to Romora with the game's link as its argument   |
| Linux   | `<Game>.desktop`   | A desktop entry that runs Romora (the AppImage) with the link      |
| Android | `<Game>.romora`    | A one-line text file holding the link, opened with Romora          |

The link is `romora://play/<game id>`. If Romora is already open, the shortcut hands the game to
the open window. A game that isn't ready to play yet (no way to play picked, or not installed)
opens its info instead.

On Windows, Linux and macOS a shortcut opens **only a small play window**, not Romora's main
window: it shows the game getting ready, syncing saves and playing, follows the game until it
closes, syncs the saves again, shows the result for a moment and then quits Romora (it stays
open, with its main window, while downloads are running). "Open Romora" in that window, a game
that needs a choice or its info first, and any error bring the main window up. Playing from
inside Romora uses the same small window and keeps the main window hidden until the game
closes (`src-tauri/src/play_window.rs`, `features/play/PlayWindow.svelte`).

Romora never replaces or deletes a file it didn't write: it lists its own files in
`.romora-shortcuts.json` in the folder (for the Desktop, in `desktop-shortcuts.json` in Romora's
app data, so nothing extra lands there), and making shortcuts again only rewrites those.
Shortcuts don't count towards storage, and changing the Shortcuts folder never moves them.

## Setting up a front end

### iiSU (Android)

iiSU hands each game file to the app set for its console, like an emulator. Add Romora as that
app for `.romora` files, the same way other launchers that use shortcut files do:

1. Point iiSU at the Shortcuts folder as a ROM folder (or add `Romora/Shortcuts/<console>` to the
   consoles you want).
2. Add `romora` to the console's file extensions.
3. Add an emulator for Romora that opens the file as a link (`routeType` `uri`, which passes
   `%ROM_URI%`), naming the full activity `com.ensapra.romora/.MainActivity` rather than
   `%PACKAGE%`.
4. Rescan. Each game's shortcut shows as a game; a game's own Launch options › Override Emulator
   can pick Romora for single games.

### ES-DE (Android)

Add Romora as an alternative emulator for the consoles you want (`es_find_rules.xml` and
`es_systems.xml` in `ES-DE/custom_systems/`), with the `.romora` extension and a command that
opens the file with Romora:

```xml
<command label="Romora">%EMULATOR_ROMORA% %ACTION%=android.intent.action.VIEW %DATA%=%ROMSAF%</command>
```

where the `ROMORA` find rule is `<entry>com.ensapra.romora/.MainActivity</entry>`.

### Daijishō (Android)

Add a custom player for the console:

- Filename regex: `^(.*)\.(?:romora)$`
- `am start` arguments: `-a android.intent.action.VIEW -n com.ensapra.romora/.MainActivity -d {file.uri} --grant-read-uri-permission`
- Turn off "Kill package processes before am start".

### Windows and Linux front ends

Point Playnite, LaunchBox or Steam ROM Manager at the Shortcuts folder and add the `.lnk` (Windows)
or `.desktop` (Linux) files as games, or copy single shortcuts to the desktop or Start menu.

## Not yet

- macOS shortcuts.
- Setting up iiSU, ES-DE or Daijishō automatically.
- Game artwork as the shortcut's icon (they use Romora's icon).
