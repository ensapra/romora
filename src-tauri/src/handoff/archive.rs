//! Save archives (SPEC §6): a ZIP the game writes and reads back. Romora treats it as one
//! opaque file but checks it before handing it to a game, and fingerprints what is inside
//! it, so a re-export of the same saves (new ZIP timestamps, same files) is not a new save.

use std::io::Read;
use std::path::{Component, Path};

use sha2::{Digest, Sha256};

const MAX_FILES: usize = 4000;
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('\\')
        && !name.contains(':')
        && Path::new(name.trim_end_matches('/')).components().all(|c| matches!(c, Component::Normal(_)))
}

/// Checks the archive is a ZIP within the spec's limits (relative names, no `..`, no links,
/// at most 4000 files and 1 GiB uncompressed), and returns a fingerprint of its entries'
/// names and contents.
pub fn check(path: &Path) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Could not open the save archive: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("The save archive is not a valid ZIP: {e}"))?;
    if zip.len() > MAX_FILES {
        return Err("The save archive holds more than 4000 files".into());
    }
    let mut entries = Vec::with_capacity(zip.len());
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("The save archive is damaged: {e}"))?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if !safe_name(&name) {
            return Err(format!("Unsafe path in the save archive: {name}"));
        }
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err("The save archive holds a link".into());
        }
        if entry.is_dir() {
            continue;
        }
        total = total.saturating_add(entry.size());
        if total > MAX_TOTAL {
            return Err("The save archive is larger than 1 GiB".into());
        }
        let mut hash = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        let mut read = 0u64;
        loop {
            let n = entry.read(&mut buf).map_err(|e| format!("The save archive is damaged: {e}"))?;
            if n == 0 {
                break;
            }
            read += n as u64;
            if read > entry.size() {
                return Err("The save archive is damaged: an entry is larger than it says".into());
            }
            hash.update(&buf[..n]);
        }
        entries.push((name, format!("{:x}", hash.finalize())));
    }
    entries.sort();
    let mut all = Sha256::new();
    for (name, digest) in entries {
        all.update(name.as_bytes());
        all.update([0]);
        all.update(digest.as_bytes());
        all.update([0]);
    }
    Ok(format!("{:x}", all.finalize()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in files {
            if name.ends_with('/') {
                zip.add_directory(*name, zip::write::SimpleFileOptions::default()).unwrap();
            } else {
                zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                zip.write_all(data).unwrap();
            }
        }
        zip.finish().unwrap();
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("romora-handoff-zip-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn same_files_give_the_same_fingerprint_whatever_the_order() {
        let d = temp("same");
        write_zip(&d.join("a.zip"), &[("0/slot1.sav", b"one"), ("0/", b""), ("1/opt.bin", b"two")]);
        write_zip(&d.join("b.zip"), &[("1/opt.bin", b"two"), ("0/slot1.sav", b"one")]);
        write_zip(&d.join("c.zip"), &[("1/opt.bin", b"two"), ("0/slot1.sav", b"ONE")]);
        assert_eq!(check(&d.join("a.zip")).unwrap(), check(&d.join("b.zip")).unwrap());
        assert_ne!(check(&d.join("a.zip")).unwrap(), check(&d.join("c.zip")).unwrap());
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn unsafe_names_and_non_zips_are_refused() {
        let d = temp("bad");
        write_zip(&d.join("up.zip"), &[("../evil", b"x")]);
        write_zip(&d.join("abs.zip"), &[("/etc/passwd", b"x")]);
        std::fs::write(d.join("not.zip"), b"hello").unwrap();
        assert!(check(&d.join("up.zip")).is_err());
        assert!(check(&d.join("abs.zip")).is_err());
        assert!(check(&d.join("not.zip")).is_err());
        std::fs::remove_dir_all(d).ok();
    }
}
