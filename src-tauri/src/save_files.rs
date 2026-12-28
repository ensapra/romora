//! Save archives. A game that keeps several save files travels as one ordinary ZIP of them:
//! no metadata inside, so any ZIP tool can open one and a ZIP made elsewhere works too.
//!
//! Sync (or the player) decides which save is current. Putting it in place never makes a
//! second decision from file times.
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
#[cfg(test)]
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

pub const ARCHIVE: &str = ".romora-saves.zip";
/// ZIP comment on archives Romora packed: their paths are exact. In any other ZIP a wrapping
/// folder may sit above the saves.
const PACKED: &str = "romora";
const MAX_FILES: usize = 9_999;
const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_TOTAL: u64 = 512 * 1024 * 1024;

/// What an archive holds.
#[derive(Debug, Default)]
pub struct Contents {
    pub files: Vec<(String, Vec<u8>)>,
    /// Romora packed it, so its paths are exact.
    pub packed: bool,
}

pub fn is_zip(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Hidden files and what macOS adds to its ZIPs.
fn junk(name: &str) -> bool {
    name.split('/').any(|part| part.starts_with('.') && part != "." && part != ".." || part == "__MACOSX")
}

/// Reads a whole archive, checked, before anything is written.
pub fn read(path: &Path) -> Result<Contents, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    read_from(file)
}

pub fn read_from(from: impl Read + std::io::Seek) -> Result<Contents, String> {
    let mut zip = zip::ZipArchive::new(from).map_err(|e| format!("The save ZIP can't be read: {e}"))?;
    if zip.len() > MAX_FILES {
        return Err("The save ZIP holds too many files".into());
    }
    let mut out = Contents { packed: zip.comment() == PACKED.as_bytes(), ..Default::default() };
    let (mut seen, mut total) = (BTreeSet::new(), 0u64);
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("The save ZIP can't be read: {e}"))?;
        // Some Windows tools write backslashes.
        let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
        let path = Path::new(name.trim_end_matches('/'));
        if name.contains(':') || !path.components().all(|c| matches!(c, Component::Normal(_))) || path.as_os_str().is_empty() {
            return Err(format!("Unsafe path in the save ZIP: {name}"));
        }
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err("The save ZIP holds a link".into());
        }
        if entry.is_dir() || name.ends_with('/') || junk(&name) {
            continue;
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(format!("The save ZIP holds {name} twice"));
        }
        let mut bytes = Vec::new();
        (&mut entry).take(MAX_FILE + 1).read_to_end(&mut bytes).map_err(|e| format!("The save ZIP can't be read: {e}"))?;
        total += bytes.len() as u64;
        if bytes.len() as u64 > MAX_FILE || total > MAX_TOTAL {
            return Err("The save ZIP is too large".into());
        }
        out.files.push((name, bytes));
    }
    Ok(out)
}

/// The top folders an archive holds; none when it can't be read.
pub fn top_folders(archive: &Path) -> BTreeSet<String> {
    let Some(mut zip) = std::fs::File::open(archive).ok().and_then(|f| zip::ZipArchive::new(f).ok()) else { return BTreeSet::new() };
    (0..zip.len())
        .filter_map(|i| zip.by_index_raw(i).ok()?.name().ok()?.split_once('/').map(|(top, _)| top.to_string()))
        .collect()
}

/// Packs `files` (path in the ZIP -> file) into `archive` unless it already holds exactly
/// them. Returns whether it wrote. No files never replaces an archive (a fresh device).
pub fn pack(files: &BTreeMap<String, PathBuf>, archive: &Path) -> Result<bool, String> {
    if files.is_empty() {
        return Ok(false);
    }
    if files.len() > MAX_FILES {
        return Err("There are too many save files to sync".into());
    }
    let (mut newest, mut total) = (UNIX_EPOCH, 0u64);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.set_comment(PACKED).map_err(|e| e.to_string())?;
    // A fixed time, so the same saves always make the same bytes.
    let options = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    for (name, path) in files {
        newest = newest.max(path.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH));
        zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
        let file = std::fs::File::open(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        let copied = std::io::copy(&mut file.take(MAX_FILE + 1), &mut zip).map_err(|e| e.to_string())?;
        total += copied;
        if copied > MAX_FILE || total > MAX_TOTAL {
            return Err(format!("{name} makes the saves too large to sync"));
        }
    }
    let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
    if std::fs::read(archive).ok().as_deref() == Some(bytes.as_slice()) {
        return Ok(false);
    }
    write(archive, &bytes)?;
    // The save list shows this time: when the player last saved, not when it was packed.
    let _ = std::fs::File::options().write(true).open(archive).and_then(|f| f.set_modified(newest));
    Ok(true)
}

/// Writes `files` (path in the ZIP -> contents) as an archive Romora packed.
pub fn pack_bytes(files: &BTreeMap<String, Vec<u8>>, archive: &Path) -> Result<(), String> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.set_comment(PACKED).map_err(|e| e.to_string())?;
    let options = zip::write::SimpleFileOptions::default().last_modified_time(zip::DateTime::default());
    for (name, bytes) in files {
        zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
        std::io::copy(&mut bytes.as_slice(), &mut zip).map_err(|e| e.to_string())?;
    }
    write(archive, &zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// The files a ZIP holds, by name, without unpacking them.
pub fn names(path: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for i in 0..zip.len().min(MAX_FILES) {
        let entry = zip.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
        if !entry.is_dir() && !name.ends_with('/') && !junk(&name) {
            out.push(name);
        }
    }
    Ok(out)
}

/// A ZIP made elsewhere, for tests.
#[cfg(test)]
pub fn wrap(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Files that reached a game's save folder under their own name (uploaded to RomM by hand, or
/// imported) and that Romora already used: name -> SHA-256.
pub const USED: &str = ".romora-used.json";
type Used = BTreeMap<String, String>;
/// Marks in [`USED`] beside the file names; no file can be called like them. The file the
/// player chose:
const CHOSEN: &str = "/chosen";
/// A file the player said no to, with its content then.
const SKIPPED: &str = "/skipped/";
/// Archives of different programs that hold one save, brought from one to the other.
const TOGETHER: &str = "/together/";

/// Every file in the save folder that isn't a Romora archive, a backup or a temporary file.
pub fn others(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            p.is_file() && !name.starts_with('.') && !name.contains(".romora-") && !name.ends_with(".handoff.zip") && ![".tmp", ".bak"].iter().any(|e| name.ends_with(e))
        })
        .collect();
    out.sort();
    out
}

fn used(dir: &Path) -> Option<Used> {
    let mut used: Used = serde_json::from_slice(&std::fs::read(dir.join(USED)).ok()?).ok()?;
    // A chosen file that is gone chooses nothing.
    if used.get(CHOSEN).is_some_and(|name| !dir.join(name).is_file()) {
        used.remove(CHOSEN);
    }
    Some(used)
}

/// What is noted for `dir`, or what holds before anything was: beside an archive, every file
/// is history.
fn used_or_history(dir: &Path) -> Result<Used, String> {
    let archived = || std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().ends_with(ARCHIVE));
    match used(dir) {
        Some(used) => Ok(used),
        None if archived() => hashes(&others(dir)),
        None => Ok(Used::new()),
    }
}

/// The player's answers in `dir`, which outlive the files being used.
fn answers(dir: &Path) -> Used {
    used(dir).unwrap_or_default().into_iter().filter(|(k, _)| k.starts_with(SKIPPED) || k.starts_with(TOGETHER)).collect()
}

/// The player doesn't want these files used; the same content isn't asked about again.
pub fn skip(dir: &Path, names: &[String]) -> Result<(), String> {
    let mut used = used_or_history(dir)?;
    for name in names {
        let bytes = std::fs::read(dir.join(name)).map_err(|e| format!("Could not read {name}: {e}"))?;
        let hash = sha256(&bytes);
        if !name.ends_with(ARCHIVE) {
            used.insert(name.clone(), hash.clone());
        }
        used.insert(format!("{SKIPPED}{name}"), hash);
        if used.get(CHOSEN) == Some(name) {
            used.remove(CHOSEN);
        }
    }
    note_used(dir, &used)
}

/// Whether the player said no to this file as it is now.
pub fn is_skipped(path: &Path) -> bool {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else { return false };
    let Some(hash) = used(dir).and_then(|u| u.get(&format!("{SKIPPED}{}", name.to_string_lossy())).cloned()) else { return false };
    std::fs::read(path).is_ok_and(|b| sha256(&b) == hash)
}

/// These archives hold one save: the newer goes over the older without asking.
pub fn join(dir: &Path, archives: &[&str]) -> Result<(), String> {
    if are_joined(dir, archives) {
        return Ok(());
    }
    let mut used = used_or_history(dir)?;
    for name in archives {
        used.insert(format!("{TOGETHER}{name}"), String::new());
        used.remove(&format!("{SKIPPED}{name}"));
    }
    note_used(dir, &used)
}

pub fn are_joined(dir: &Path, archives: &[&str]) -> bool {
    used(dir).is_some_and(|u| archives.iter().all(|a| u.contains_key(&format!("{TOGETHER}{a}"))))
}

/// Whether the player chose a file for the next start.
pub fn has_chosen(dir: &Path) -> bool {
    used(dir).is_some_and(|u| u.contains_key(CHOSEN))
}

/// Files in `dir` that are new since the last note; None when nothing was noted yet.
pub fn new_since(dir: &Path) -> Option<Vec<PathBuf>> {
    let before = used(dir)?;
    let files = others(dir);
    let now = hashes(&files).ok()?;
    Some(files.into_iter().filter(|p| { let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned(); before.get(&n) != now.get(&n) }).collect())
}

/// Notes just these files as used.
pub fn note(dir: &Path, files: &[PathBuf]) -> Result<(), String> {
    let mut used = used_or_history(dir)?;
    used.extend(hashes(files)?);
    note_used(dir, &used)
}

fn hashes(files: &[PathBuf]) -> Result<Used, String> {
    files.iter().map(|p| Ok((p.file_name().unwrap_or_default().to_string_lossy().into_owned(), sha256(&std::fs::read(p).map_err(|e| e.to_string())?)))).collect()
}

fn note_used(dir: &Path, used: &Used) -> Result<(), String> {
    write(&dir.join(USED), &serde_json::to_vec(used).map_err(|e| e.to_string())?)
}

/// A file name without the version tag RomM adds (`Game [2026-12-16_14-39-12-000].sav`).
pub fn untagged(name: &str) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    if let Some(open) = stem.rfind(" [") {
        let tag = &stem[open + 2..];
        let is_tag = tag.ends_with(']')
            && tag.len() == 24
            && tag[..tag.len() - 1].chars().all(|c| c.is_ascii_digit() || c == '-' || c == '_');
        if is_tag {
            return format!("{}{ext}", &stem[..open]);
        }
    }
    name.to_string()
}

/// The files that arrived beside `archive` since the last time, in the order they go in: told
/// by content, never by time. On a device that sees the game for the first time, the archive
/// is the save and what lies beside it is history. `loose`: also files that aren't ZIPs.
pub fn pending(archive: &Path, loose: bool) -> Result<Vec<PathBuf>, String> {
    let Some(dir) = archive.parent() else { return Ok(Vec::new()) };
    let files = others(dir);
    let now = hashes(&files)?;
    let before = match used(dir) {
        Some(used) => used,
        None if archive.exists() => return Ok(Vec::new()),
        None => Used::new(),
    };
    let chosen = before.get(CHOSEN);
    let mut new: Vec<_> = files.into_iter().filter(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        chosen.is_none_or(|c| *c == name) && before.get(&name) != now.get(&name) && (loose || is_zip(p))
    }).collect();
    // Of several that arrived together, the last changed goes over the others.
    new.sort_by_key(|p| p.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH));
    Ok(new)
}

/// The `pending` files that go in at the next start. With progress in `archive`, only the one
/// the player chose does: a save never takes another's place without being asked about.
pub fn next_in(archive: &Path, loose: bool) -> Result<Vec<PathBuf>, String> {
    let chosen = archive.parent().is_some_and(has_chosen);
    if archive.exists() && !chosen { Ok(Vec::new()) } else { pending(archive, loose) }
}

/// Before the program's first archive is written in `dir`: saves lying there that it never got
/// stay new, so the player is asked about them instead of them passing for history.
pub fn before_first_archive(archive: &Path) -> Result<(), String> {
    let Some(dir) = archive.parent() else { return Ok(()) };
    if archive.exists() || used(dir).is_some() || others(dir).is_empty() { return Ok(()); }
    note_used(dir, &Used::new())
}

/// What the `next_in` files hold, as one set of save files. They go in after the archive.
/// Call `took` once they are in place.
pub fn arrived(archive: &Path, loose: bool) -> Result<Vec<(String, Vec<u8>)>, String> {
    let new = next_in(archive, loose)?;
    if let Some(dir) = archive.parent().filter(|dir| archive.exists() && used(dir).is_none()) {
        took(dir)?;
    }
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for path in new {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if is_zip(&path) {
            out.extend(read(&path).map_err(|e| format!("{name}: {e}"))?.files);
        } else {
            // Under the name the game gave it, so it goes over the game's own file.
            out.insert(untagged(&name), std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?);
        }
    }
    Ok(out.into_iter().collect())
}

/// Hides copies of `path` that still carry RomM's version tag: a game that reads every file in
/// its folder could load one of them instead.
pub fn hide_tagged(path: &Path) -> Result<(), String> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().map(|n| n.to_string_lossy().into_owned())) else { return Ok(()) };
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let other = entry.file_name().to_string_lossy().into_owned();
        if other != name && untagged(&other) == name {
            std::fs::rename(entry.path(), sidecar(&entry.path(), "backup")).map_err(|e| format!("Could not move {other} aside: {e}"))?;
        }
    }
    Ok(())
}

/// Forgets which files were used: the save folder holds another playthrough's save now.
pub fn forget_used(dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(dir.join(USED)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Could not reset {USED}: {e}")),
        _ => Ok(()),
    }
}

/// Notes that everything in the save folder has been used.
pub fn took(dir: &Path) -> Result<(), String> {
    let mut used = answers(dir);
    used.extend(hashes(&others(dir))?);
    note_used(dir, &used)
}

/// Notes files written since `since`, when a game ran: the game made them, nobody brought them.
pub fn made(dir: &Path, since: SystemTime) -> Result<(), String> {
    let files = others(dir);
    let written: Vec<_> = files.iter().filter(|p| p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= since)).cloned().collect();
    if written.is_empty() {
        return Ok(());
    }
    note(dir, &written)
}

/// The player chose this file as the save: it alone goes in at the next start, even when
/// Romora used the same one before.
pub fn choose(dir: &Path, name: &str) -> Result<(), String> {
    let mut used = answers(dir);
    used.extend(hashes(&others(dir))?);
    used.remove(name);
    used.remove(&format!("{SKIPPED}{name}"));
    used.insert(CHOSEN.into(), name.to_string());
    note_used(dir, &used)
}

/// Where a path from someone else's ZIP belongs under `root`: over a file already there when
/// one matches (ignoring wrapping folders), else as the ZIP has it.
pub fn existing(root: &Path, name: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = name.split('/').collect();
    let tail = (0..parts.len()).map(|i| root.join(parts[i..].iter().collect::<PathBuf>())).find(|p| p.is_file());
    if tail.is_some() || parts.len() > 1 {
        return tail;
    }
    // A loose file: the only one of that name, wherever the game keeps it.
    fn walk(dir: &Path, name: &str, depth: usize, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && depth > 0 && !entry.file_name().to_string_lossy().starts_with('.') {
                walk(&entry.path(), name, depth - 1, out);
            } else if kind.is_file() && entry.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
                out.push(entry.path());
            }
        }
    }
    let mut found = Vec::new();
    walk(root, name, 12, &mut found);
    (found.len() == 1).then(|| found.remove(0))
}

/// Puts every file in place, or none: all are written beside their targets first, and a
/// failed swap is undone. Files already the same are left alone. Returns how many changed;
/// with `keep`, each replaced file stays beside the new one as a hidden backup.
pub fn place(files: Vec<(PathBuf, Vec<u8>)>, keep: bool) -> Result<usize, String> {
    let mut seen = BTreeSet::new();
    if let Some((path, _)) = files.iter().find(|(p, _)| !seen.insert(p.to_string_lossy().to_lowercase())) {
        return Err(format!("Two saves belong in the same place: {}", path.display()));
    }
    let undo = |staged: &[(PathBuf, PathBuf, PathBuf)]| {
        for (_, new, _) in staged {
            let _ = std::fs::remove_file(new);
        }
    };
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new();
    for (path, bytes) in files {
        if std::fs::read(&path).ok().as_deref() == Some(bytes.as_slice()) {
            continue;
        }
        let (new, old) = (sidecar(&path, "tmp"), sidecar(&path, "backup"));
        staged.push((path.clone(), new.clone(), old));
        let written = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(""))).and_then(|_| std::fs::write(&new, bytes));
        if let Err(e) = written {
            undo(&staged);
            return Err(format!("Could not write {}: {e}", path.display()));
        }
    }
    for (i, (path, new, old)) in staged.iter().enumerate() {
        let had = path.exists();
        let swapped = if had { std::fs::rename(path, old) } else { Ok(()) }.and_then(|_| std::fs::rename(new, path));
        if let Err(e) = swapped {
            for (path, _, old) in staged[..i].iter().rev() {
                let _ = std::fs::remove_file(path);
                if old.exists() {
                    let _ = std::fs::rename(old, path);
                }
            }
            if had && !path.exists() {
                let _ = std::fs::rename(old, path);
            }
            undo(&staged);
            return Err(format!("Could not replace {}: {e}", path.display()));
        }
    }
    if !keep {
        for (_, _, old) in &staged {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(staged.len())
}

/// Writes beside the target, then renames, so a crash never leaves half a save.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("Invalid save path")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let tmp = sidecar(path, "tmp");
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not write {}: {e}", path.display())
    })
}

/// A new hidden name beside `path`, one no sync or pack picks up.
fn sidecar(path: &Path, kind: &str) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    path.with_file_name(format!(".{name}.romora-{kind}-{stamp}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("romora-save-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn zip_of(names: &[&str]) -> std::io::Cursor<Vec<u8>> {
        std::io::Cursor::new(wrap(&names.iter().map(|n| (*n, &b"x"[..])).collect::<Vec<_>>()))
    }

    #[test]
    fn reads_any_zip_but_never_an_unsafe_path() {
        let names = |z| read_from(z).map(|c| c.files.into_iter().map(|(n, _)| n).collect::<Vec<_>>());
        assert_eq!(names(zip_of(&["a/b.sav", "__MACOSX/a/b.sav", ".DS_Store", "c\\d.sav"])).unwrap(), ["a/b.sav", "c/d.sav"]);
        for bad in ["../x", "/etc/x", "C:/x", "a/../../x", "..\\x"] {
            assert!(names(zip_of(&[bad])).is_err(), "{bad}");
        }
        assert!(names(zip_of(&["a.sav", "A.sav"])).is_err(), "the same file on Windows");
    }

    #[test]
    fn placing_is_all_or_nothing() {
        let d = tmp("place");
        std::fs::write(d.join("one"), b"old").unwrap();
        std::fs::write(d.join("file"), b"x").unwrap();
        // The second can't be written (its folder is a file), so the first stays.
        assert!(place(vec![(d.join("one"), b"new".to_vec()), (d.join("file/two"), b"new".to_vec())], false).is_err());
        assert_eq!(std::fs::read(d.join("one")).unwrap(), b"old");
        assert_eq!(place(vec![(d.join("one"), b"new".to_vec())], false).unwrap(), 1);
        assert_eq!(place(vec![(d.join("one"), b"new".to_vec())], false).unwrap(), 0);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2, "nothing left behind");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn files_of_any_kind_that_arrive_are_used_once() {
        let d = tmp("arrived");
        let archive = d.join("port.romora-saves.zip");
        let names = || arrived(&archive, true).unwrap().into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        std::fs::write(d.join("other.romora-saves.zip"), b"another port").unwrap();
        std::fs::write(d.join("zelda.gci"), b"raw").unwrap();
        std::fs::write(d.join("upload.zip"), zip_of(&["slot/save"]).into_inner()).unwrap();
        // No archive yet: whatever is there is the save.
        assert_eq!(names(), ["slot/save", "zelda.gci"]);
        assert_eq!(arrived(&archive, false).unwrap().len(), 1);
        took(&d).unwrap();
        assert!(names().is_empty());
        std::fs::write(d.join("zelda.gci"), b"a new upload").unwrap();
        std::fs::write(d.join("any.ext"), b"x").unwrap();
        assert_eq!(names(), ["any.ext", "zelda.gci"]);
        took(&d).unwrap();
        choose(&d, "any.ext").unwrap();
        assert_eq!(names(), ["any.ext"], "imported again on purpose");
        std::fs::write(d.join("Game.srm"), b"an emulator's").unwrap();
        assert_eq!(names(), ["any.ext"], "the choice goes in alone");
        made(&d, SystemTime::now() + std::time::Duration::from_secs(60)).unwrap();
        assert_eq!(names(), ["any.ext"]);
        std::fs::File::options().write(true).open(d.join("any.ext")).unwrap().set_modified(UNIX_EPOCH).unwrap();
        made(&d, SystemTime::now() - std::time::Duration::from_secs(60)).unwrap();
        assert_eq!(names(), ["any.ext"], "what a game wrote didn't arrive");
        // A new device that has the archive uses that, not the old uploads beside it.
        std::fs::remove_file(d.join(USED)).unwrap();
        std::fs::write(&archive, b"zip").unwrap();
        assert!(names().is_empty());
        std::fs::write(d.join("later.sav"), b"x").unwrap();
        assert!(names().is_empty(), "progress is not replaced without asking");
        assert_eq!(pending(&archive, true).unwrap(), [d.join("later.sav")]);
        choose(&d, "later.sav").unwrap();
        assert_eq!(names(), ["later.sav"]);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn one_file_is_chosen_and_romms_tag_is_dropped() {
        let d = tmp("choose");
        let archive = d.join("card.romora-saves.zip");
        let tagged = "01-GZ2E-gczelda2 [2026-12-15_22-16-30-182].gci";
        for (name, bytes) in [("card.romora-saves.zip", "zip"), (tagged, "raw"), ("other.gci", "x")] {
            std::fs::write(d.join(name), bytes).unwrap();
        }
        assert!(pending(&archive, true).unwrap().is_empty());
        choose(&d, "other.gci").unwrap();
        choose(&d, tagged).unwrap();
        assert_eq!(pending(&archive, true).unwrap(), [d.join(tagged)]);
        assert_eq!(arrived(&archive, true).unwrap(), [("01-GZ2E-gczelda2.gci".to_string(), b"raw".to_vec())]);
        // Choosing the archive again.
        took(&d).unwrap();
        assert!(pending(&archive, true).unwrap().is_empty());
        std::fs::remove_dir_all(d).ok();
    }
}
