//! The files a game needs from the player (`files`: the game, BIOS, firmware, keys) and the
//! `ready` check. Romora finds each in the player's library (the game's ROM, the console's
//! BIOS folder), refuses a file whose hash isn't listed, and hands it over with the file's
//! `import` command. What was imported is remembered per install, so it isn't repeated: a game
//! installed anew gets everything again.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::command::{Access, Call, Outcome, Runner};
use super::manifest::{File, FileType, Game, Handoff};

/// Where Romora looks for a game's files.
pub struct Library<'a> {
    pub rom: &'a Path,
    /// The BIOS folder for a console (RomM slug).
    pub bios_dir: &'a dyn Fn(&str) -> PathBuf,
    /// The game's console, for BIOS entries that name none.
    pub system: &'a str,
}

/// Hashes larger files are not read for (a BIOS, a key or a ROM that needs checking is far smaller).
const MAX_HASHED: u64 = 8 * 1024 * 1024 * 1024;

fn sha256(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn stamp(path: &Path) -> Option<String> {
    let meta = path.metadata().ok()?;
    let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}|{}|{modified}", path.display(), meta.len()))
}

/// The file in the library that fills `file`, if one does.
fn find(file: &File, lib: &Library) -> Result<Option<PathBuf>, String> {
    if file.kind == FileType::Game {
        // Its hash is checked only before an import: a game file can be large.
        return Ok((lib.rom.is_file() && file.accepts(lib.rom)).then(|| lib.rom.to_path_buf()));
    }
    let dir = (lib.bios_dir)(file.system.as_deref().unwrap_or(lib.system));
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(None) };
    let mut candidates: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file() && file.accepts(p)).collect();
    candidates.sort();
    if file.sha256.is_empty() {
        // Without a hash only a single candidate is a safe guess.
        return Ok((candidates.len() == 1).then(|| candidates.remove(0)));
    }
    for path in candidates {
        if path.metadata().is_ok_and(|m| m.len() <= MAX_HASHED) && file.hash_allowed(&sha256(&path)?) {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn still_open(name: &str) -> String {
    format!("{name} is still open (maybe in the background). Close it, then press Play again.")
}

/// Imports every file the game still needs, then runs `ready`. `imported` is what earlier
/// runs already handed over (file id to stamp); it is updated as files are imported.
/// Returns notes for the player; an error means the game can't start yet.
/// `install`: when the game's present install began, where Romora can tell. One noted without it
/// (by an older Romora) is imported once more, which changes nothing in the game.
pub fn set_up(handoff: &Handoff, game: Option<&Game>, lib: &Library, runner: &dyn Runner, install: Option<i64>, imported: &mut BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    let mut missing = Vec::new();
    for file in handoff.files_for(game) {
        let Some(path) = find(file, lib)? else {
            if !file.optional {
                missing.push(file);
            }
            continue;
        };
        let Some(stamp) = stamp(&path).map(|s| install.map_or(s.clone(), |at| format!("{s}|{at}"))) else { continue };
        if imported.get(&file.id) == Some(&stamp) {
            continue;
        }
        if file.kind == FileType::Game && !file.sha256.is_empty() && !file.hash_allowed(&sha256(&path)?) {
            return Err(format!("Your copy of the game ({}) isn't one {} accepts.", path.display(), handoff.name));
        }
        let call = Call { command: &file.import, file: Some((&path, Access::Read)), rom: Some(lib.rom), game: game.map(|g| g.id.as_str()) };
        match runner.run(&call)? {
            Outcome::Done(_) => {
                imported.insert(file.id.clone(), stamp);
            }
            Outcome::Unsupported => notes.push(format!("{} can't take {} from Romora; add it in the game.", handoff.name, file.label)),
            Outcome::BadFile(e) => return Err(format!("{} refused {} ({}): {e}", handoff.name, file.label, path.display())),
            Outcome::Busy => return Err(still_open(&handoff.name)),
            Outcome::Denied => return Err(format!("{} didn't allow Romora to add {}. Allow it when {} asks, then press Play again.", handoff.name, file.label, handoff.name)),
            other => return Err(format!("{} could not add {}: {other:?}", handoff.name, file.label)),
        }
    }
    let label = |id: &str| handoff.files.iter().find(|f| f.id == id).map_or_else(|| id.to_string(), |f| f.label.clone());
    let where_ = |f: &File| match f.kind {
        FileType::Game => "your copy of the game".to_string(),
        _ => format!("the {} BIOS folder", f.system.as_deref().unwrap_or(lib.system)),
    };
    if let Some(ready) = &handoff.ready {
        let call = Call { command: ready, file: None, rom: Some(lib.rom), game: game.map(|g| g.id.as_str()) };
        return match runner.run(&call)? {
            Outcome::Done(_) | Outcome::Unsupported => Ok(notes),
            Outcome::Missing(ids) => {
                let names: Vec<String> = ids.iter().map(|id| label(id)).collect();
                Err(format!("{} still needs: {}. Put them in {}, then press Play again.", handoff.name, names.join(", "), missing.first().map_or("the BIOS folder".into(), |f| where_(f))))
            }
            Outcome::Busy => Err(still_open(&handoff.name)),
            Outcome::Denied => Err(format!("{} didn't allow Romora to check its files. Allow it when {} asks, then press Play again.", handoff.name, handoff.name)),
            // A failed check doesn't block Play: the game will say what it lacks itself.
            other => {
                notes.push(format!("{} could not check its files: {other:?}", handoff.name));
                Ok(notes)
            }
        };
    }
    if let Some(first) = missing.first() {
        let names: Vec<&str> = missing.iter().map(|f| f.label.as_str()).collect();
        return Err(format!("{} needs {}. Put it in {}, then press Play again.", handoff.name, names.join(", "), where_(first)));
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Game {
        imported: RefCell<Vec<String>>,
        ready: bool,
    }

    impl Runner for Game {
        fn run(&self, call: &Call) -> Result<Outcome, String> {
            match call.command[0].as_str() {
                "--ready" if self.ready => Ok(Outcome::Done(String::new())),
                "--ready" => Ok(Outcome::Missing(vec!["bios".into()])),
                _ => {
                    self.imported.borrow_mut().push(call.file.unwrap().0.file_name().unwrap().to_string_lossy().into_owned());
                    Ok(Outcome::Done(String::new()))
                }
            }
        }
    }

    fn manifest(sha: &str, ready: bool) -> Handoff {
        let ready = if ready { r#", "ready": ["--ready"]"# } else { "" };
        Handoff::parse(&format!(
            r#"{{ "handoff": 1, "name": "Emu", "kind": "emulator", "launch": {{ "program": {{ "linux": "emu" }} }},
               "files": [ {{ "id": "bios", "type": "bios", "system": "gba", "label": "GBA BIOS", "extensions": ["bin"], {sha} "import": ["--bios", "{{file}}"] }},
                          {{ "id": "extra", "type": "other", "label": "Extra", "optional": true, "extensions": ["dat"], "import": ["--extra", "{{file}}"] }} ]{ready} }}"#
        ))
        .unwrap()
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("romora-handoff-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bios/gba")).unwrap();
        dir
    }

    #[test]
    fn bios_is_found_by_hash_imported_once_and_wrong_files_are_skipped() {
        let dir = temp("hash");
        std::fs::write(dir.join("bios/gba/other.bin"), b"wrong").unwrap();
        std::fs::write(dir.join("bios/gba/gba_bios.bin"), b"right").unwrap();
        let sha = format!(r#""sha256": ["{}"],"#, sha256(&dir.join("bios/gba/gba_bios.bin")).unwrap());
        let h = manifest(&sha, false);
        let bios = |s: &str| dir.join("bios").join(s);
        let lib = Library { rom: &dir.join("game.gba"), bios_dir: &bios, system: "gba" };
        let game = Game { imported: RefCell::default(), ready: true };
        let mut done = BTreeMap::new();
        set_up(&h, None, &lib, &game, None, &mut done).unwrap();
        set_up(&h, None, &lib, &game, None, &mut done).unwrap();
        assert_eq!(*game.imported.borrow(), ["gba_bios.bin"]);
        // Installed anew: it lost what it was given.
        for install in [1000, 1000, 2000] {
            set_up(&h, None, &lib, &game, Some(install), &mut done).unwrap();
        }
        assert_eq!(game.imported.borrow().len(), 3);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn missing_files_block_play_with_their_names() {
        let dir = temp("missing");
        let bios = |s: &str| dir.join("bios").join(s);
        let lib = Library { rom: &dir.join("game.gba"), bios_dir: &bios, system: "gba" };
        let game = Game { imported: RefCell::default(), ready: false };
        let without_ready = set_up(&manifest("", false), None, &lib, &game, None, &mut BTreeMap::new()).unwrap_err();
        assert!(without_ready.contains("GBA BIOS") && without_ready.contains("gba BIOS folder"), "{without_ready}");
        let with_ready = set_up(&manifest("", true), None, &lib, &game, None, &mut BTreeMap::new()).unwrap_err();
        assert!(with_ready.contains("still needs: GBA BIOS"), "{with_ready}");
        // Two files without a hash: no guessing.
        std::fs::write(dir.join("bios/gba/a.bin"), b"a").unwrap();
        std::fs::write(dir.join("bios/gba/b.bin"), b"b").unwrap();
        assert!(set_up(&manifest("", false), None, &lib, &game, None, &mut BTreeMap::new()).is_err());
        std::fs::remove_file(dir.join("bios/gba/b.bin")).unwrap();
        set_up(&manifest("", false), None, &lib, &game, None, &mut BTreeMap::new()).unwrap();
        assert_eq!(*game.imported.borrow(), ["a.bin"]);
        std::fs::remove_dir_all(dir).ok();
    }
}
