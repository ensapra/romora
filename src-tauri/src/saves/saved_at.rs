//! When each save was made, remembered by its content in `<saves folder>/.romora/saved-at.json`.
//!
//! Picking another save copies it over the save in use and backs that one up, so both copies get
//! a new file time. The game's page orders saves by the time remembered here instead, so picking
//! one never moves it, or the one it replaced, in the list.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use super::files::sha1_hex;
use super::records::meta_dir;

/// The saves list and the backups list are read at the same time; one updates the file at once.
static LOCK: Mutex<()> = Mutex::new(());

/// For each file, its content's sha1 and the earliest time that content was seen: now or at an
/// earlier listing. `files` are each file's path and its own time (Unix seconds).
pub(crate) fn saved_at(saves_root: &Path, files: &[(&Path, i64)]) -> Vec<Option<(String, i64)>> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = meta_dir(saves_root).join("saved-at.json");
    let mut known: BTreeMap<String, i64> = crate::json_file::read_json(&path).unwrap_or_default();
    let mut changed = false;
    let out = files
        .iter()
        .map(|(file, at)| {
            let sha1 = sha1_hex(&std::fs::read(file).ok()?);
            let when = known.entry(sha1.clone()).or_insert_with(|| {
                changed = true;
                *at
            });
            if *at < *when {
                *when = *at;
                changed = true;
            }
            Some((sha1, *when))
        })
        .collect();
    if changed {
        crate::json_file::write_json(&path, &known);
    }
    out
}

/// When each of `files` was made (Unix seconds), whatever its own file time says since.
pub(crate) fn made_at(saves_root: &Path, files: &[std::path::PathBuf]) -> BTreeMap<std::path::PathBuf, i64> {
    let timed: Vec<(&Path, i64)> = files.iter().filter_map(|p| Some((p.as_path(), super::files::mtime(&p.metadata().ok()?)))).collect();
    let made = saved_at(saves_root, &timed);
    timed.iter().zip(made).filter_map(|((p, _), at)| Some((p.to_path_buf(), at?.1))).collect()
}

/// Notes that a save with this content (sha1) existed at `at` (Unix seconds), such as when RomM
/// got it: a copy downloaded now shows when it was made, not when it arrived.
pub(crate) fn remember(saves_root: &Path, sha1: &str, at: i64) {
    if at <= 0 {
        return;
    }
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = meta_dir(saves_root).join("saved-at.json");
    let mut known: BTreeMap<String, i64> = crate::json_file::read_json(&path).unwrap_or_default();
    if known.get(sha1).is_some_and(|&when| when <= at) {
        return;
    }
    known.insert(sha1.to_string(), at);
    crate::json_file::write_json(&path, &known);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_keeps_its_time_when_it_is_copied_again() {
        let root = std::env::temp_dir().join(format!("romora-saved-at-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let (a, b) = (root.join("a.sav"), root.join("b.sav"));
        std::fs::write(&a, b"first").unwrap();
        std::fs::write(&b, b"second").unwrap();
        let first = saved_at(&root, &[(&a, 100), (&b, 200)]);
        assert_eq!(first.iter().map(|s| s.as_ref().unwrap().1).collect::<Vec<_>>(), vec![100, 200]);
        // "first" comes back as the save in use, written now: it keeps the time it was made.
        std::fs::write(&b, b"first").unwrap();
        let again = saved_at(&root, &[(&b, 900)]);
        assert_eq!(again[0], first[0]);
        // A file that can't be read has no time.
        assert_eq!(saved_at(&root, &[(&root.join("gone"), 5)]), vec![None]);
        // Downloaded now, but RomM had it earlier: it shows RomM's time.
        std::fs::write(&a, b"from romm").unwrap();
        remember(&root, &sha1_hex(b"from romm"), 50);
        remember(&root, &sha1_hex(b"from romm"), 70);
        assert_eq!(saved_at(&root, &[(&a, 900)])[0].as_ref().unwrap().1, 50);
        std::fs::remove_dir_all(root).ok();
    }
}
