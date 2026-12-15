//! Where a program keeps its own data on this computer, for save locations that live there.
//!
//! `{borealis_data:Org/App}` is the data folder of a program built on borealis
//! (https://github.com/encounter/borealis), such as Dusklight. The player can move it in the
//! program (default, portable or a custom folder); borealis records the choice in
//! `data_location.json`, looked for beside the program first, then in the SDL preference
//! folder. Romora reads it the same way, so saves are found wherever the player put them.

use std::path::{Path, PathBuf};

const DESCRIPTOR: &str = "data_location.json";
/// The folder beside the program that borealis's portable mode uses (Dusklight's choice).
const PORTABLE: &str = "data";

/// SDL's preference folder for `org`/`app`: `%APPDATA%\Org\App` on Windows,
/// `~/.local/share/Org/App` (or `$XDG_DATA_HOME`) on Linux, `~/Library/Application Support/Org/App` on macOS.
/// None on Android, where a program's data folder is its own and out of reach.
pub fn preference_folder(org: &str, app: &str) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    return Some(dirs::data_dir()?.join(org).join(app));
    #[cfg(target_os = "android")]
    {
        let _ = (org, app);
        None
    }
}

/// The data folder a borealis program uses, given its preference folder and its own folder.
pub fn borealis_data(preference: &Path, program_dir: &Path) -> PathBuf {
    for descriptor in [program_dir.join(DESCRIPTOR), preference.join(DESCRIPTOR)] {
        let Ok(text) = std::fs::read_to_string(&descriptor) else { continue };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        if json.get("version").and_then(|v| v.as_i64()) != Some(1) {
            continue;
        }
        match json.get("mode").and_then(|m| m.as_str()) {
            Some("default") => return preference.to_path_buf(),
            Some("portable") => return program_dir.join(PORTABLE),
            Some("custom") => match json.get("customPath").and_then(|p| p.as_str()).filter(|p| !p.is_empty()) {
                Some(path) => return PathBuf::from(path),
                // borealis skips a custom descriptor without a path and reads the next one.
                None => continue,
            },
            _ => continue,
        }
    }
    preference.to_path_buf()
}

/// Fills `{borealis_data:Org/App}` in `path`. Left as is when the placeholder is malformed,
/// so the caller's check for unfilled placeholders refuses it.
pub fn fill(path: &str, program_dir: &Path) -> String {
    const OPEN: &str = "{borealis_data:";
    let Some(start) = path.find(OPEN) else { return path.to_string() };
    let Some(len) = path[start..].find('}') else { return path.to_string() };
    let name = &path[start + OPEN.len()..start + len];
    let Some((org, app)) = name.split_once('/').filter(|(o, a)| valid(o) && valid(a)) else { return path.to_string() };
    let Some(preference) = preference_folder(org, app) else { return path.to_string() };
    let data = borealis_data(&preference, program_dir);
    format!("{}{}{}", &path[..start], data.to_string_lossy(), &path[start + len + 1..])
}

fn valid(part: &str) -> bool {
    !part.is_empty() && part.len() <= 64 && part.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.') && part != "." && part != ".."
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-appdata-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn follows_the_players_data_folder_choice() {
        let root = tmp("borealis");
        let (pref, program) = (root.join("pref"), root.join("program"));
        std::fs::create_dir_all(&pref).unwrap();
        std::fs::create_dir_all(&program).unwrap();
        // Nothing chosen: the preference folder.
        assert_eq!(borealis_data(&pref, &program), pref);
        // A custom folder, recorded in the preference folder (Pau's OpenCloud folder).
        let custom = root.join("Cloud/Saves/Twilight Princess");
        std::fs::write(pref.join(DESCRIPTOR), serde_json::json!({"version": 1, "mode": "custom", "customPath": custom}).to_string()).unwrap();
        assert_eq!(borealis_data(&pref, &program), custom);
        // Portable, recorded beside the program: that one is read first.
        std::fs::write(program.join(DESCRIPTOR), r#"{"version":1,"mode":"portable"}"#).unwrap();
        assert_eq!(borealis_data(&pref, &program), program.join("data"));
        // Unknown formats and custom without a path are skipped, as borealis does.
        std::fs::write(program.join(DESCRIPTOR), r#"{"version":2,"mode":"portable"}"#).unwrap();
        assert_eq!(borealis_data(&pref, &program), custom);
        std::fs::write(pref.join(DESCRIPTOR), r#"{"version":1,"mode":"custom"}"#).unwrap();
        assert_eq!(borealis_data(&pref, &program), pref);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn fills_only_well_formed_names() {
        let program = Path::new("/nowhere/dusklight");
        let filled = fill("{borealis_data:TwilitRealm/Dusklight}/USA", program);
        if let Some(pref) = preference_folder("TwilitRealm", "Dusklight") {
            assert_eq!(filled, format!("{}/USA", pref.to_string_lossy()));
        }
        for bad in ["{borealis_data:../x}/a", "{borealis_data:Org}/a", "{borealis_data:Org/../x}/a"] {
            assert_eq!(fill(bad, program), bad);
        }
    }
}
