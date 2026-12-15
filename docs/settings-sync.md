# Settings sync

Signed in with GitHub, Romora keeps the player's preferences in a **secret gist on their
own GitHub account** (file `romora-settings.json`), so a new device picks them up.

- **What syncs:** theme, artwork shape, games per row, show name, show console, button
  icons, and ★ favourite choices. Votes sync as GitHub reactions instead.
- **What never syncs:** RomM addresses, usernames, passwords or tokens, the GitHub token,
  folder paths, anything about the library. Nothing is written to the Romora repository.
- **Emulator and port settings:** graphics options, enhancements and button bindings of
  installed emulators and ports, read from and written into their own config files. Each
  Addon entry lists which settings travel (`setup.sync`, see
  [addon-entries.md](addon-entries.md#setupsync-settings-that-follow-the-player)); nothing
  else in those files is ever read or written. Folder paths, values Romora sets itself
  (BIOS and save folders, the game window) and device-specific choices (renderer, GPU, screen
  size) stay on each device. Picked up at start-up, after each game closes and on "Sync now";
  a program installed later gets the synced settings at the next sync. On a device's first
  sync, settings already in the gist win; after that the newest change wins, per setting.
  Settings are only written into config files the program has already made, and never while a
  game runs. Android: RetroArch only, through Romora's shared folder (other Android apps keep
  their settings in their own storage). Turn it off with Settings › Sync › What to sync ›
  Romora only.
- **Secret gist:** not listed or searchable, but anyone with its link can open it. For
  more, set a passphrase in Settings › GitHub: preferences are then encrypted on the
  device (PBKDF2-SHA256, 310,000 rounds, AES-256-GCM) and the gist only holds ciphertext.
  The passphrase stays on each device and is never uploaded; enter it once per device.
- **Optional:** everything works without GitHub. Each setting and ★ choice remembers when
  it last changed; on sign-in (however much later), the device and the gist are merged key
  by key and the newest change wins, so nothing from either side is lost.
- **When:** merged at start-up and right after signing in; pushed two seconds after a
  change.
- **Off switch:** Settings › GitHub › Sync settings with GitHub. Deleting the gist on
  GitHub removes the synced copy; Romora makes a new one on the next change.

Needs the Romora GitHub App to have the **Gists: Read and write** account permission.
