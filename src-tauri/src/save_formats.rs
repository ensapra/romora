//! Which save file each emulator writes per console, whether a game's current save carries
//! over to another way to play, and the copy that lets one save move between emulators that
//! keep it the same way under different file names (mGBA `.sav` and RetroArch `.srm`).
//!
//! The data is each emulator entry's `save_formats` (Romora profiles Addon). Emulators without
//! it are "unknown": Romora never guesses that a save carries over.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

use serde::Serialize;
use tauri::State;

use crate::catalog::{Kind, Manifest, SaveFormat};
use crate::library::Library;
use crate::platforms;

const PORT_ARCHIVE: &str = ".romora-saves.zip";

/// The save file an emulator writes for this console, when its entry says.
pub fn of<'a>(m: &'a Manifest, system: &str) -> Option<&'a SaveFormat> {
    if m.kind != Kind::Emulator {
        return None;
    }
    m.save_formats.iter().find(|f| f.systems.iter().any(|s| platforms::same(s, system)))
}

/// How a save file with this extension is laid out on this console, when every emulator that
/// writes that extension agrees.
pub fn format_of_ext(catalog: &[Manifest], system: &str, ext: &str) -> Option<String> {
    let mut found = catalog.iter().filter_map(|m| of(m, system)).filter(|f| f.ext.eq_ignore_ascii_case(ext)).map(|f| f.format.as_str());
    let first = found.next()?;
    found.all(|f| f == first).then(|| first.to_string())
}

/// The id a port's save archive is named after.
fn archive_id(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Whether the game's current save works with a way to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Compat {
    /// Same file, or the same layout under another name (Romora copies it over at start).
    Works,
    /// It keeps saves its own way: the game starts without the current save, which stays put.
    New,
    /// Its save layout isn't known.
    Unknown,
}

/// Can `m` use the save in `file` (a file name in the game's save folder)?
pub fn compat(catalog: &[Manifest], m: &Manifest, system: &str, file: &str) -> Compat {
    if let Some(port) = file.strip_suffix(PORT_ARCHIVE) {
        return if m.kind == Kind::Port && archive_id(&m.id) == port { Compat::Works } else { Compat::New };
    }
    if m.kind == Kind::Port {
        return Compat::New;
    }
    let Some(target) = of(m, system) else { return Compat::Unknown };
    let Some((_, ext)) = file.rsplit_once('.') else { return Compat::Unknown };
    if ext.eq_ignore_ascii_case(&target.ext) {
        return Compat::Works;
    }
    match format_of_ext(catalog, system, ext) {
        Some(f) if f == target.format => Compat::Works,
        Some(_) => Compat::New,
        None => Compat::Unknown,
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}

/// Before an emulator starts: when the game's newest save is another emulator's file with the
/// same layout, copy it to the name this emulator reads, so one save carries over. The other
/// file stays (sync later moves it to the backups); an older file in the way is kept as
/// `<name>.<time>.bak`. Returns a note for the player when it copied.
pub fn adopt(catalog: &[Manifest], m: &Manifest, system: &str, save_dir: &Path, rom: &Path) -> Result<Option<String>, String> {
    let Some(target) = of(m, system) else { return Ok(None) };
    let Some(stem) = rom.file_stem().map(|s| s.to_string_lossy().to_lowercase()) else { return Ok(None) };
    let Ok(entries) = std::fs::read_dir(save_dir) else { return Ok(None) };
    let source = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let Some((s, ext)) = name.rsplit_once('.') else { return false };
            !name.starts_with('.')
                && s.to_lowercase() == stem
                && !ext.eq_ignore_ascii_case(&target.ext)
                && format_of_ext(catalog, system, ext).as_deref() == Some(target.format.as_str())
        })
        .filter_map(|p| Some((modified(&p)?, p)))
        .max();
    let Some((when, source)) = source else { return Ok(None) };
    let file_name = format!("{}.{}", source.file_stem().unwrap_or_default().to_string_lossy(), target.ext);
    let dest = save_dir.join(&file_name);
    if modified(&dest).is_some_and(|t| t >= when) {
        return Ok(None);
    }
    if dest.exists() {
        let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let aside = save_dir.join(format!("{file_name}.{secs}.bak"));
        std::fs::rename(&dest, &aside).map_err(|e| format!("Could not keep the old {file_name}: {e}"))?;
    }
    let tmp = save_dir.join(format!(".{file_name}.romora-tmp"));
    std::fs::copy(&source, &tmp).map_err(|e| format!("Could not copy your save for {}: {e}", m.name))?;
    std::fs::rename(&tmp, &dest).map_err(|e| format!("Could not copy your save for {}: {e}", m.name))?;
    // Newest now, so sync keeps this copy as the game's one save.
    let _ = std::fs::File::options().write(true).open(&dest).and_then(|f| f.set_modified(SystemTime::now()));
    let from = source.file_name().unwrap_or_default().to_string_lossy();
    Ok(Some(format!("Your save ({from}) was copied as {file_name} for {}.", m.name)))
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveCompat {
    /// The game's current save file, if it has one.
    pub file: Option<String>,
    /// By way-to-play id.
    pub options: BTreeMap<String, Compat>,
}

/// Whether the game's current save (on this device, else on RomM) works with each way to play.
#[tauri::command]
pub async fn save_compat(lib: State<'_, Library>, id: String, options: Vec<String>) -> Result<SaveCompat, String> {
    let game = lib.game_file(&id).await?;
    let Some(file) = crate::saves::latest_save(&lib, &id, &game.save_dir).await else {
        return Ok(SaveCompat { file: None, options: BTreeMap::new() });
    };
    let catalog = crate::catalog::all();
    let options = options
        .into_iter()
        .filter_map(|o| {
            let m = catalog.iter().find(|m| m.id == o)?;
            Some((o, compat(&catalog, m, &game.platform, &file)))
        })
        .collect();
    Ok(SaveCompat { file: Some(file), options })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::entry;
    use serde_json::json;

    fn catalog() -> Vec<Manifest> {
        let build = json!([{ "platform": "windows-x86_64", "asset": "\\.zip$" }]);
        let emu = |id: &str, ext: &str, format: &str| {
            entry(json!({ "id": id, "name": id, "kind": "emulator", "systems": ["gba"], "source": { "repo": format!("a/{id}") }, "builds": build,
                "save_formats": [{ "systems": ["gba"], "ext": ext, "format": format }] }))
        };
        vec![
            emu("mgba", "sav", "raw"),
            emu("retroarch", "srm", "raw"),
            emu("bizhawk", "SaveRAM", "bizhawk"),
            entry(json!({ "id": "other", "name": "Other", "kind": "emulator", "systems": ["gba"], "source": { "repo": "a/other" }, "builds": build })),
            entry(json!({ "id": "port", "name": "Port", "kind": "port", "source": { "repo": "a/port" }, "builds": build,
                "games": [{ "platform": "gba", "title": "Game" }] })),
        ]
    }

    fn by(cat: &[Manifest], id: &str) -> Manifest {
        cat.iter().find(|m| m.source_id == id).unwrap().clone()
    }

    #[test]
    fn tells_which_ways_to_play_can_use_a_save() {
        let cat = catalog();
        let c = |id: &str, file: &str| compat(&cat, &by(&cat, id), "gba", file);
        assert_eq!(c("mgba", "Game.sav"), Compat::Works);
        assert_eq!(c("retroarch", "Game.sav"), Compat::Works, "same layout, other name");
        assert_eq!(c("bizhawk", "Game.sav"), Compat::New);
        assert_eq!(c("mgba", "Game.SaveRAM"), Compat::New);
        assert_eq!(c("bizhawk", "Game.saveram"), Compat::Works);
        assert_eq!(c("other", "Game.sav"), Compat::Unknown);
        assert_eq!(c("mgba", "Game.xyz"), Compat::Unknown);
        assert_eq!(c("port", "Game.sav"), Compat::New);
        let port = by(&cat, "port");
        let archive = format!("{}{PORT_ARCHIVE}", archive_id(&port.id));
        assert_eq!(c("port", &archive), Compat::Works);
        assert_eq!(c("mgba", &archive), Compat::New);
    }

    #[test]
    fn copies_a_save_with_the_same_layout_for_the_next_emulator() {
        let cat = catalog();
        let dir = std::env::temp_dir().join(format!("romora-save-formats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rom = Path::new("/games/gba/Game.gba");
        std::fs::write(dir.join("Game.sav"), b"progress").unwrap();
        std::fs::write(dir.join("Game.SaveRAM"), b"bizhawk").unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(dir.join("Game.SaveRAM")).unwrap().set_modified(old).unwrap();

        let note = adopt(&cat, &by(&cat, "retroarch"), "gba", &dir, rom).unwrap();
        assert!(note.is_some());
        assert_eq!(std::fs::read(dir.join("Game.srm")).unwrap(), b"progress");
        assert!(dir.join("Game.sav").is_file(), "the original stays");
        // Already in place: nothing more to do.
        assert_eq!(adopt(&cat, &by(&cat, "retroarch"), "gba", &dir, rom).unwrap(), None);
        // BizHawk keeps saves its own way: never fed another layout.
        assert_eq!(adopt(&cat, &by(&cat, "bizhawk"), "gba", &dir, rom).unwrap(), None);
        assert_eq!(std::fs::read(dir.join("Game.SaveRAM")).unwrap(), b"bizhawk");
        std::fs::remove_dir_all(dir).ok();
    }
}
