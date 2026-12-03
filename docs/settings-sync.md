# Settings sync

Signed in with GitHub, Romora keeps the player's preferences in a **secret gist on their
own GitHub account** (file `romora-settings.json`), so a new device picks them up.

- **What syncs:** theme, artwork shape, games per row, show name, show console, button
  icons. Favourites sync separately, as stars on the projects' GitHub repos.
- **What never syncs:** RomM addresses, usernames, passwords or tokens, the GitHub token,
  folder paths, anything about the library. Nothing is written to the Romora repository.
- **Secret gist:** not listed or searchable, but anyone with its link can open it. For
  more, set a passphrase in Settings › GitHub: preferences are then encrypted on the
  device (PBKDF2-SHA256, 310,000 rounds, AES-256-GCM) and the gist only holds ciphertext.
  The passphrase stays on each device and is never uploaded; enter it once per device.
- **When:** pulled at start-up and right after signing in; pushed two seconds after a
  change. Whichever side changed last wins.
- **Off switch:** Settings › GitHub › Sync settings with GitHub. Deleting the gist on
  GitHub removes the synced copy; Romora makes a new one on the next change.

Needs the Romora GitHub App to have the **Gists: Read and write** account permission
(see [scores.md](scores.md)).
