//! Romora's shared folder on Android (`<storage>/Romora`), for apps that open games by path
//! (RetroArch): the game is put there before it starts, and the app's settings file there is
//! kept pointing at the folder Romora syncs saves from. Plain file work, tested off Android.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The game file and the files it names (a `.cue` sheet's tracks, a `.gdi`'s, an `.m3u`'s
/// discs), when they sit in its folder.
pub fn game_files(rom: &Path) -> Vec<PathBuf> {
    let mut files = vec![rom.to_path_buf()];
    let ext = rom.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let Some(dir) = rom.parent() else { return files };
    if !matches!(ext.as_str(), "cue" | "gdi" | "m3u") {
        return files;
    }
    let Ok(text) = std::fs::read_to_string(rom) else { return files };
    for line in text.lines() {
        let line = line.trim();
        let name = match ext.as_str() {
            "m3u" => (!line.is_empty() && !line.starts_with('#')).then_some(line),
            // `FILE "Track 01.bin" BINARY`, and `.gdi` lines also quote names with spaces.
            _ => quoted(line).or_else(|| (ext == "gdi").then(|| line.split_whitespace().nth(4)).flatten()),
        };
        let Some(name) = name else { continue };
        let path = dir.join(name);
        // Only plain names in the same folder (or below it) are copied.
        if !name.contains("..") && Path::new(name).is_relative() && path.is_file() && !files.contains(&path) {
            files.push(path);
        }
    }
    files
}

fn quoted(line: &str) -> Option<&str> {
    let start = line.find('"')? + 1;
    let end = start + line[start..].find('"')?;
    Some(&line[start..end])
}

/// Where games go in the shared folder, by console.
pub fn games(platform: &str) -> PathBuf {
    Path::new("games").join(crate::library::sanitize(platform))
}

/// Whether Android's file picker shows this file: it does in shared storage and on SD cards,
/// but not in any app's own folders, where Romora keeps games unless the player chose another.
pub fn picker_reaches(file: &Path) -> bool {
    let path = file.to_string_lossy();
    let app_folder = ["/Android/data/", "/Android/obb/"].iter().any(|dir| path.contains(dir));
    path.starts_with("/storage/") && !app_folder
}

/// Copies the game into `to` (its files keep their names and layout) unless the same files
/// are already there, and returns where the game file is now.
pub fn copy_game(rom: &Path, to: &Path) -> Result<PathBuf, String> {
    let from = rom.parent().unwrap_or(Path::new(""));
    for file in game_files(rom) {
        let rel = file.strip_prefix(from).unwrap_or(&file);
        let dest = to.join(rel);
        let same = dest.metadata().ok().map(|m| m.len()) == file.metadata().ok().map(|m| m.len());
        if same {
            continue;
        }
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        }
        let tmp = dest.with_extension("romora-tmp");
        std::fs::copy(&file, &tmp).map_err(|e| format!("Could not copy {} to the shared folder: {e}", file.display()))?;
        std::fs::rename(&tmp, &dest).map_err(|e| format!("Could not copy {} to the shared folder: {e}", file.display()))?;
    }
    Ok(to.join(rom.file_name().unwrap_or_default()))
}

/// `text` (a `key = "value"` settings file) with each of `values` set, other lines untouched.
pub fn set_values(text: &str, values: &BTreeMap<String, String>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for (key, value) in values {
        let line = format!("{key} = \"{}\"", value.replace('"', ""));
        match lines.iter().position(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key)) {
            Some(i) => lines[i] = line,
            None => lines.push(line),
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Writes `values` into the settings file at `path`, creating it when missing.
pub fn write_config(path: &Path, values: &BTreeMap<String, String>) -> Result<(), String> {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    let new = set_values(&old, values);
    if new == old {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    }
    std::fs::write(path, new).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("romora-shared-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sets_only_romoras_keys() {
        let values: BTreeMap<String, String> = [("savefile_directory".to_string(), "/s/ra".to_string())].into();
        let text = "video_fullscreen = \"true\"\nsavefile_directory = \"default\"\n";
        assert_eq!(set_values(text, &values), "video_fullscreen = \"true\"\nsavefile_directory = \"/s/ra\"\n");
        assert_eq!(set_values("", &values), "savefile_directory = \"/s/ra\"\n");
    }

    #[test]
    fn copies_a_cue_sheet_with_its_tracks_once() {
        let dir = temp("cue");
        let game = dir.join("games");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Crash.cue"), "FILE \"Crash (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"../secret\" BINARY\n").unwrap();
        std::fs::write(game.join("Crash (Track 1).bin"), "data").unwrap();
        std::fs::write(game.join("Other.bin"), "x").unwrap();
        let shared = dir.join("shared/psx");
        let rom = copy_game(&game.join("Crash.cue"), &shared).unwrap();
        assert_eq!(rom, shared.join("Crash.cue"));
        assert!(shared.join("Crash (Track 1).bin").is_file());
        assert!(!shared.join("Other.bin").exists());
        // Unchanged files are not copied again.
        std::fs::write(shared.join("Crash (Track 1).bin"), "same").unwrap();
        copy_game(&game.join("Crash.cue"), &shared).unwrap();
        assert_eq!(std::fs::read_to_string(shared.join("Crash (Track 1).bin")).unwrap(), "same");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_picker_reaches_shared_storage_but_no_app_folder() {
        for (path, reached) in [
            ("/storage/emulated/0/Roms/wiiu/Zelda.wua", true),
            ("/storage/1234-ABCD/wiiu/Zelda.wua", true),
            ("/storage/emulated/0/Android/data/app.romora/files/roms/Zelda.wua", false),
            ("/data/user/0/app.romora/roms/wiiu/Zelda.wua", false),
        ] {
            assert_eq!(picker_reaches(Path::new(path)), reached, "{path}");
        }
        assert_eq!(games("wiiu"), Path::new("games/wiiu"));
    }

    #[test]
    fn copies_a_plain_game_file() {
        let dir = temp("plain");
        std::fs::write(dir.join("Wario Land 4.gba"), "rom").unwrap();
        let rom = copy_game(&dir.join("Wario Land 4.gba"), &dir.join("out/gba")).unwrap();
        assert_eq!(std::fs::read_to_string(rom).unwrap(), "rom");
        std::fs::remove_dir_all(dir).ok();
    }
}
