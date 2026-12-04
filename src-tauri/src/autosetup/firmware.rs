//! Getting missing BIOS files from the player's RomM server, which keeps firmware per
//! platform. Files are checked against RomM's SHA-1 before they are kept.

use std::path::Path;

use crate::catalog::Bios;
use crate::config::RommAuth;
use crate::library::sanitize;
use crate::romm::{self, Firmware};

use super::bios;

/// Server files worth downloading: those whose name fits one of the missing entries.
pub fn wanted<'a>(available: &'a [Firmware], missing: &[&Bios]) -> Vec<&'a Firmware> {
    available
        .iter()
        .filter(|f| missing.iter().any(|b| b.files.iter().any(|p| bios::matches(p, &f.file_name))))
        .collect()
}

fn sha1_hex(bytes: &[u8]) -> String {
    sha1_smol::Sha1::from(bytes).digest().to_string()
}

/// Writes a downloaded file into `dir` when it is what the server said it is.
pub fn keep(dir: &Path, f: &Firmware, bytes: &[u8]) -> Result<(), String> {
    if let Some(expected) = f.sha1_hash.as_deref().filter(|h| !h.is_empty()) {
        if !sha1_hex(bytes).eq_ignore_ascii_case(expected) {
            return Err(format!("{} from RomM did not match its checksum", f.file_name));
        }
    }
    let name = sanitize(&f.file_name);
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let tmp = dir.join(format!(".{name}.part"));
    std::fs::write(&tmp, bytes).map_err(|e| format!("Could not save {name}: {e}"))?;
    std::fs::rename(&tmp, dir.join(&name)).map_err(|e| format!("Could not save {name}: {e}"))
}

/// Downloads the server's firmware for `system` that fits the missing entries. Returns how
/// many files it saved; a server without firmware (or without the scope) saves none.
pub async fn fetch(auth: &RommAuth, system: &str, missing: &[&Bios], dir: &Path) -> Result<usize, String> {
    let available = romm::list_firmware(auth, system).await?;
    let mut saved = 0;
    for f in wanted(&available, missing) {
        let bytes = romm::download_firmware(auth, f).await?;
        keep(dir, f, &bytes)?;
        saved += 1;
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fw(name: &str, sha1: Option<&str>) -> Firmware {
        Firmware { id: 1, file_name: name.into(), sha1_hash: sha1.map(str::to_string), missing_from_fs: false }
    }

    fn entry(files: &[&str]) -> Bios {
        Bios { system: "psx".into(), name: "BIOS".into(), id: None, files: files.iter().map(|s| s.to_string()).collect(), optional: false, hint: None }
    }

    #[test]
    fn picks_only_files_that_fill_a_gap() {
        let available = [fw("scph5501.bin", None), fw("readme.txt", None), fw("SCPH1001.BIN", None)];
        let b = entry(&["scph*.bin"]);
        let names: Vec<&str> = wanted(&available, &[&b]).iter().map(|f| f.file_name.as_str()).collect();
        assert_eq!(names, ["scph5501.bin", "SCPH1001.BIN"]);
        assert!(wanted(&available, &[]).is_empty());
    }

    #[test]
    fn keeps_files_only_when_the_checksum_matches() {
        let dir = std::env::temp_dir().join(format!("romora-fw-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let good = sha1_hex(b"bios");
        keep(&dir, &fw("scph5501.bin", Some(&good)), b"bios").unwrap();
        assert_eq!(std::fs::read(dir.join("scph5501.bin")).unwrap(), b"bios");
        assert!(keep(&dir, &fw("other.bin", Some(&good)), b"tampered").is_err());
        assert!(!dir.join("other.bin").exists());
        // Names from the server never leave the folder.
        keep(&dir, &fw("../../evil.bin", None), b"x").unwrap();
        assert!(!dir.parent().unwrap().join("evil.bin").exists());
        std::fs::remove_dir_all(dir).ok();
    }
}
