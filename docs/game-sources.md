# Game sources

How Romora finds games when an earlier version left more than one place they come from. Downloads
from RomM use the regular download queue (see the Downloads tab).

## Several sources

Welcome and Settings › Library set the one source: a RomM server or a folder in RomM's layout
(`roms/<console>/<game>`). Earlier versions could add more sources, and had **Add ROMs**, which
copied games into an "Imported games" folder and added it as a source. Neither is in the app any
more, but sources already in `config.json` keep working:

- The **first source** has plain game ids (`romm:<n>`, `local:<path>`). RomM save sync uses this
  source, or the separate RomM sign-in for saves.
- **Added sources** have ids of their own (`source:<id>:romm:<n>`), their own download folder
  (`<games folder>/sources/<id>/`) and their own saves folder. An added RomM server became a plain
  folder of its downloads when Romora moved to one RomM connection.
- A source that can't be reached (server down, folder unplugged) is left out; the others still
  show.

On Android, a folder comes from the system folder picker (Storage Access Framework). Romora keeps
the permission, reads the folder's file list without copying, and copies a game's files (with its
`.cue` tracks or `.m3u` discs) into its own storage when the game starts.

## Checks still to do

Record the device, Romora version and result before ticking one.

- [ ] Android: pick a games folder on internal storage and on an SD card; restart; games still list and play.
- [ ] Android: revoke the folder permission in Android settings; the Library says why its games are gone.
