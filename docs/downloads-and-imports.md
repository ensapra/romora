# Game sources and ROM imports

How Romora finds games when there is more than one place they come from, and how **Add ROMs**
works. Downloads from RomM use the regular download queue (see the Downloads tab).

## Several sources

Welcome adds the first source; Settings › Library adds more and removes them. Each source is a
RomM server or a folder in RomM's layout (`roms/<console>/<game>`).

- The **first source** keeps the game ids it always had (`romm:<n>`, `local:<path>`), so play
  history, favourites and choices carry over. RomM save sync uses this source, or the separate
  RomM sign-in for saves.
- **Added sources** get ids of their own (`source:<id>:romm:<n>`), their own keychain entry for
  the sign-in, their own download folder (`<games folder>/sources/<id>/`) and their own saves
  folder. Two servers with the same file never collide.
- A source that can't be reached (server down, folder unplugged) is listed with its error and
  its games are left out; the others still show. Removing a source never deletes its files.

On Android, a folder comes from the system folder picker (Storage Access Framework). Romora keeps
the permission, reads the folder's file list without copying, and copies a game's files (with its
`.cue` tracks or `.m3u` discs) into its own storage when the game starts.

## Add ROMs

In **Library**, choose **Add ROMs**, then select one or more files or a folder. Romora copies the
selection into its own "Imported games" folder and leaves the originals untouched. The first
import adds that folder as a source. Folders are scanned for console folders the same way a games
folder is; for a file whose console can't be told, pick the console and import again. Disc
playlists such as `.cue` and `.m3u` keep their tracks together when those files are selected too.

When a game with the same name is already there, choose **Skip duplicates** or **Keep both with a
new name**. Progress shows scanning and copying, and **Cancel import** stops after removing the
game being copied; games already copied stay.

## Checks still to do

Record the device, Romora version and result before ticking one.

### Desktop

- [ ] Add a second RomM server and a second folder; restart; all games show, and each plays.
- [ ] Unplug a folder source's drive; its games disappear, the others stay, Settings shows why.
- [ ] Import a ROM file and a console folder; they appear in the Library, originals unchanged.
- [ ] Import a file with an unknown extension after choosing its console.
- [ ] Import a duplicate with each choice; skip keeps the existing file, keep both adds a copy.
- [ ] Cancel an import while copying; the partial game is removed, earlier ones stay.
- [ ] Import a `.cue` or `.m3u` with its tracks; it still opens from the imported folder.

### Android device

- [ ] Pick a games folder on internal storage and on an SD card; restart; games still list and play.
- [ ] Revoke the folder permission in Android settings; Settings shows the folder as unavailable.
- [ ] Import a file and a folder through the system picker; cancel one import halfway.
- [ ] Pick a custom cover (PNG, JPEG or WebP under 8 MB).
