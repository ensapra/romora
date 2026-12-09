//! Where the games are in a games folder. Shared by the desktop folder scanner
//! ([`super::folder`]) and the Android document-tree scanner ([`super::saf`]), so both read
//! the same layouts the same way.
//!
//! - RomM's layouts (`roms/<console>/`, `<console>/roms/`) and a plain folder per console.
//! - Console folders named loosely: `romm_gba`, `GBA ROMs`, `Game Boy Advance` (see
//!   [`platforms::console_in_name`]).
//! - Games in sub-folders at any depth (`gba/Zelda games/x.gba`), up to [`MAX_DEPTH`].
//! - Loose ROMs with no console folder, when the file type names one console (`x.gba`).
//!
//! A folder is one multi-file game when its files are one game (discs of one title, or a
//! single `.m3u` playlist); otherwise it groups games and is read further.

use crate::platforms;

/// The sub-folder RomM keeps ROMs in.
pub const ROMS_FOLDER: &str = "roms";
/// How many folders deep games are looked for, so a huge tree stays quick.
pub const MAX_DEPTH: usize = 8;
/// Folders that never hold games, at any depth.
const NOT_GAMES_DIRS: &[&str] = &[
    "bios", "firmware", "saves", "states", "screenshots", "config", "assets", "resources", "media", "images",
    "videos", "manuals", "covers", "boxart", "snaps", "downloaded_media", "cheats", "themes",
];
/// Files that sit next to ROMs but are not games.
const NOT_ROMS: &[&str] = &[
    "txt", "nfo", "pdf", "jpg", "jpeg", "png", "webp", "gif", "bmp", "xml", "json", "dat", "db", "ini", "cfg",
    "srm", "sav", "state", "eep", "fla", "sra", "mpk", "dsv", "mcd", "mcr", "rtc", "nv", "bak", "tmp", "romora-tmp",
    "mp4", "mkv", "avi", "webm", "mp3", "ogg", "wav", "flac", "log", "html", "htm", "url", "lnk", "sfv", "md5",
    "ips", "bps", "ups", "cht",
];
/// Sub-folders RomM keeps inside a multi-file game for its extras.
const GAME_EXTRAS: &[&str] = &["dlc", "hack", "manual", "mod", "patch", "update", "version", "demo", "translation", "prototype"];
/// Files that start a multi-file game, best first. Anything else falls back to the first file.
const MAIN_FILES: &[&str] = &["m3u", "cue", "gdi", "ccd", "mds", "chd", "iso", "cso", "pbp"];

/// A folder tree to look for games in: the device's file system or an Android document tree.
pub trait Tree {
    /// The entries directly inside `dir` (`""` is the chosen folder), as (name, is folder).
    fn list(&self, dir: &str) -> Vec<(String, bool)>;
}

/// One game found: its path inside the chosen folder (`/` between parts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    pub is_folder: bool,
    pub platform: String,
    /// The file to launch inside a multi-file game folder.
    pub launch: Option<String>,
}

pub fn ext_of(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

pub fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// Whether a file could be a game (not hidden, not a picture, save, note...).
pub fn is_rom_name(name: &str) -> bool {
    !hidden(name) && !NOT_ROMS.contains(&ext_of(name).as_str())
}

/// The file to launch among a multi-file game's files: a playlist or disc sheet if there is
/// one, otherwise the first file by name.
pub fn choose_main<S: AsRef<str>>(files: &[S]) -> Option<&S> {
    let mut sorted: Vec<&S> = files.iter().filter(|f| is_rom_name(f.as_ref())).collect();
    sorted.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));
    MAIN_FILES
        .iter()
        .find_map(|want| sorted.iter().find(|f| ext_of(f.as_ref()) == *want).copied())
        .or_else(|| sorted.first().copied())
}

/// "Super Mario World (USA) [!].sfc" -> "Super Mario World", like RomM's name without tags.
pub fn title_from_file(file_name: &str, is_folder: bool) -> String {
    let stem = if is_folder { file_name } else { file_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(file_name) };
    let mut out = String::new();
    let mut depth = 0i32;
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let clean = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() { stem.to_string() } else { clean }
}

/// A file's title with disc, side and track numbers dropped, so one game's files compare equal.
fn disc_title(file_name: &str) -> String {
    let mut s: String = title_from_file(file_name, false).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    loop {
        let without_number = s.trim_end_matches(|c: char| c.is_ascii_digit());
        let word = ["disc", "disk", "cd", "side", "track"].iter().find(|w| without_number.ends_with(*w) && without_number.len() < s.len());
        match word {
            Some(w) => s = without_number[..without_number.len() - w.len()].to_string(),
            None => return s,
        }
    }
}

fn is_game_extra(folder: &str) -> bool {
    let lower = folder.to_lowercase();
    GAME_EXTRAS.iter().any(|e| lower == *e || lower.strip_suffix('s') == Some(e) || lower.strip_suffix("es") == Some(e))
}

/// The launch file when a folder's files are one game, or `None` when it groups games.
/// Only RomM's extras folders (`dlc`, `update`...) may sit beside a game's files. A folder
/// with one file and nothing else just holds that game, so the file is the game.
pub fn game_folder_launch<'a>(names: &'a [String], subfolders: &[String]) -> Option<&'a String> {
    if !subfolders.iter().all(|f| hidden(f) || NOT_GAMES_DIRS.contains(&f.to_lowercase().as_str()) || is_game_extra(f)) {
        return None;
    }
    let files: Vec<&String> = names.iter().filter(|n| is_rom_name(n)).collect();
    if files.len() == 1 && subfolders.is_empty() {
        return None;
    }
    let playlists: Vec<&&String> = files.iter().filter(|n| ext_of(n) == "m3u").collect();
    if playlists.len() == 1 {
        return Some(playlists[0]);
    }
    let first = disc_title(files.first()?);
    files.iter().all(|f| disc_title(f) == first).then(|| choose_main(names)).flatten()
}

/// The console of a game, from its folders (`ancestors`, outermost first) and its file type:
/// the nearest folder naming a console, else a file type only one console uses, else the
/// single console-level folder it sits in (so unknown consoles still group together).
pub fn platform_for(ancestors: &[&str], ext: &str) -> Option<String> {
    if let Some(slug) = ancestors.iter().rev().find_map(|a| platforms::console_in_name(a)) {
        return Some(slug.0.to_string());
    }
    if let Some(slug) = platforms::for_extension(ext) {
        return Some(slug.to_string());
    }
    let named: Vec<&&str> = ancestors.iter().filter(|a| !a.eq_ignore_ascii_case(ROMS_FOLDER)).collect();
    (named.len() == 1).then(|| platforms::slug_for_folder(named[0]))
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

/// Every game in the tree, in folder order.
pub fn find_games(tree: &impl Tree) -> Vec<Found> {
    let top = tree.list("");
    let mut out = Vec::new();
    // Like RomM, a library with a `roms/` folder keeps all its games there.
    match top.iter().find(|(n, dir)| *dir && n.eq_ignore_ascii_case(ROMS_FOLDER)) {
        Some((roms, _)) => walk(tree, roms, tree.list(roms), 1, true, false, &mut out),
        None => walk(tree, "", top, 0, true, false, &mut out),
    }
    out
}

fn walk(tree: &impl Tree, dir: &str, mut listing: Vec<(String, bool)>, depth: usize, console_level: bool, in_console: bool, out: &mut Vec<Found>) {
    listing.sort();
    let ancestors: Vec<&str> = if dir.is_empty() { Vec::new() } else { dir.split('/').collect() };
    for (name, is_dir) in listing {
        if hidden(&name) {
            continue;
        }
        let path = join(dir, &name);
        if !is_dir {
            if let Some(platform) = is_rom_name(&name).then(|| platform_for(&ancestors, &ext_of(&name))).flatten() {
                out.push(Found { path, is_folder: false, platform, launch: None });
            }
            continue;
        }
        let lower = name.to_lowercase();
        if NOT_GAMES_DIRS.contains(&lower.as_str()) || depth >= MAX_DEPTH {
            continue;
        }
        let console = platforms::console_in_name(&name);
        // Console folders always hold games. A name that only mentions a console inside a
        // console folder ("Final Fantasy VII (PSX)") may still be a game.
        let container = console_level || lower == ROMS_FOLDER || console.is_some_and(|(_, exact)| exact || !in_console);
        let inner = tree.list(&path);
        if !container {
            let (dirs, files): (Vec<_>, Vec<_>) = inner.iter().partition(|(_, d)| *d);
            let names: Vec<String> = files.into_iter().map(|(n, _)| n.clone()).collect();
            let subfolders: Vec<String> = dirs.into_iter().map(|(n, _)| n.clone()).filter(|n| !hidden(n)).collect();
            if let Some(launch) = game_folder_launch(&names, &subfolders) {
                if let Some(platform) = platform_for(&ancestors, &ext_of(launch)) {
                    out.push(Found { path, is_folder: true, platform, launch: Some(launch.clone()) });
                }
                continue;
            }
        }
        walk(tree, &path, inner, depth + 1, false, in_console || console.is_some(), out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A tree from a list of file paths; folders are implied.
    struct Paths(BTreeMap<String, Vec<(String, bool)>>);
    impl Paths {
        fn new(files: &[&str]) -> Self {
            let mut map: BTreeMap<String, Vec<(String, bool)>> = BTreeMap::new();
            for f in files {
                let parts: Vec<&str> = f.split('/').collect();
                for i in 0..parts.len() {
                    let parent = parts[..i].join("/");
                    let entry = (parts[i].to_string(), i + 1 < parts.len());
                    let list = map.entry(parent).or_default();
                    if !list.contains(&entry) {
                        list.push(entry);
                    }
                }
            }
            Paths(map)
        }
    }
    impl Tree for Paths {
        fn list(&self, dir: &str) -> Vec<(String, bool)> {
            self.0.get(dir).cloned().unwrap_or_default()
        }
    }

    fn found(files: &[&str]) -> Vec<(String, String)> {
        let mut v: Vec<_> = find_games(&Paths::new(files)).into_iter().map(|f| (f.platform, f.path)).collect();
        v.sort();
        v
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut v: Vec<_> = v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        v.sort();
        v
    }

    #[test]
    fn finds_games_in_sub_folders_at_any_depth() {
        assert_eq!(
            found(&[
                "roms/gba/Zelda games/Minish Cap.gba",
                "roms/gba/Zelda games/Oracle/Ages.gba",
                "roms/gba/Zelda games/Oracle/Seasons.gba",
                "roms/gba/Metroid.gba",
            ]),
            pairs(&[
                ("gba", "roms/gba/Zelda games/Minish Cap.gba"),
                ("gba", "roms/gba/Zelda games/Oracle/Ages.gba"),
                ("gba", "roms/gba/Zelda games/Oracle/Seasons.gba"),
                ("gba", "roms/gba/Metroid.gba"),
            ])
        );
    }

    #[test]
    fn recognises_loosely_named_console_folders() {
        assert_eq!(
            found(&[
                "romm_gba/Metroid.gba",
                "Game Boy Advance ROMs/Zelda.bin",
                "My SNES games/Hacks/Mario.bin",
                "Nintendo/n64/Mario 64.bin",
                "PS1-roms/Crash/Crash.cue",
                "PS1-roms/Crash/Crash.bin",
            ]),
            pairs(&[
                ("gba", "romm_gba/Metroid.gba"),
                ("gba", "Game Boy Advance ROMs/Zelda.bin"),
                ("snes", "My SNES games/Hacks/Mario.bin"),
                ("n64", "Nintendo/n64/Mario 64.bin"),
                ("psx", "PS1-roms/Crash"),
            ])
        );
    }

    #[test]
    fn loose_roms_use_their_file_type_and_ambiguous_ones_are_left_out() {
        assert_eq!(
            found(&["Metroid.gba", "Mario.sfc", "Unknown.iso", "readme.txt", "stuff/deep/thing.bin"]),
            pairs(&[("gba", "Metroid.gba"), ("snes", "Mario.sfc")])
        );
    }

    #[test]
    fn tells_multi_file_games_from_folders_of_games() {
        let games = find_games(&Paths::new(&[
            "psx/Final Fantasy VII (PSX)/FF7 (Disc 1).cue",
            "psx/Final Fantasy VII (PSX)/FF7 (Disc 1).bin",
            "psx/Final Fantasy VII (PSX)/FF7 (Disc 2).cue",
            "psx/Final Fantasy VII (PSX)/FF7 (Disc 2).bin",
            "psx/Final Fantasy VII (PSX)/manual/ff7.pdf",
            "psx/Metal Gear/mgs.m3u",
            "psx/Metal Gear/mgs_disc1.chd",
            "psx/Metal Gear/mgs_disc2.chd",
            "psx/RPGs/Chrono Cross.chd",
            "psx/RPGs/Legend of Dragoon.chd",
            "switch/Zelda/Zelda.nsp",
            "switch/Zelda/update/v1.nsp",
            "gba/bios/gba_bios.bin",
        ]));
        let got: Vec<(&str, bool, Option<&str>)> = games.iter().map(|g| (g.path.as_str(), g.is_folder, g.launch.as_deref())).collect();
        assert_eq!(
            got,
            [
                ("psx/Final Fantasy VII (PSX)", true, Some("FF7 (Disc 1).cue")),
                ("psx/Metal Gear", true, Some("mgs.m3u")),
                ("psx/RPGs/Chrono Cross.chd", false, None),
                ("psx/RPGs/Legend of Dragoon.chd", false, None),
                ("switch/Zelda", true, Some("Zelda.nsp")),
            ]
        );
    }

    #[test]
    fn unknown_console_folders_still_group_their_games() {
        assert_eq!(found(&["My Stuff/x.bin", "roms_extra/a/b/c.bin"]), pairs(&[("my stuff", "My Stuff/x.bin")]));
    }

    #[test]
    fn stops_at_the_depth_limit() {
        let deep = format!("gba/{}x.gba", "a/".repeat(MAX_DEPTH));
        let ok = format!("gba/{}x.gba", "b/".repeat(MAX_DEPTH - 2));
        let games = find_games(&Paths::new(&[&deep, &ok]));
        assert_eq!(games.iter().map(|g| g.path.clone()).collect::<Vec<_>>(), [ok]);
    }

    #[test]
    fn disc_titles_ignore_disc_numbers() {
        assert_eq!(disc_title("mgs_disc1.chd"), "mgs");
        assert_eq!(disc_title("Game (USA) (Disc 2) (Track 01).bin"), "game");
        assert_eq!(disc_title("Game CD2 Track03.bin"), "game");
        assert_ne!(disc_title("Chrono Cross.chd"), disc_title("Legend of Dragoon.chd"));
    }
}
