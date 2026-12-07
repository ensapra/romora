//! Getting BIOS, firmware and key files from the player's RomM server, which keeps them per
//! platform under Firmware. Before a game, every file RomM has for the console that is not
//! in the console's BIOS folder yet is downloaded there, checked against RomM's SHA-1.

use std::path::Path;

use crate::config::RommAuth;
use crate::library::sanitize;
use crate::romm::{self, Firmware, FirmwareError};

fn sha1_hex(bytes: &[u8]) -> String {
    sha1_smol::Sha1::from(bytes).digest().to_string()
}

/// Whether `dir` already has this file: same name, and the same size when RomM knows it.
pub fn have(dir: &Path, f: &Firmware) -> bool {
    let Ok(meta) = std::fs::metadata(dir.join(sanitize(&f.file_name))) else { return false };
    meta.is_file() && (f.file_size_bytes == 0 || meta.len() == f.file_size_bytes)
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

/// Downloads every firmware file the server has for `system` that `dir` lacks. Returns how
/// many it saved. A file that fails its checksum is skipped, not fatal.
pub async fn sync(auth: &RommAuth, system: &str, dir: &Path, replace: bool) -> Result<usize, FirmwareError> {
    let available = romm::list_firmware(auth, system).await?;
    let mut saved = 0;
    // The folder first: only names it doesn't have at all.
    let wanted = |f: &&Firmware| if replace { !have(dir, f) } else { !dir.join(sanitize(&f.file_name)).exists() };
    for f in available.iter().filter(wanted) {
        let bytes = romm::download_firmware(auth, f).await?;
        if keep(dir, f, &bytes).is_ok() {
            saved += 1;
        }
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fw(name: &str, size: u64, sha1: Option<&str>) -> Firmware {
        Firmware { id: 1, file_name: name.into(), file_size_bytes: size, sha1_hash: sha1.map(str::to_string), missing_from_fs: false }
    }

    #[test]
    fn keeps_files_only_when_the_checksum_matches() {
        let dir = std::env::temp_dir().join(format!("romora-fw-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let good = sha1_hex(b"bios");
        let f = fw("scph5501.bin", 4, Some(&good));
        assert!(!have(&dir, &f));
        keep(&dir, &f, b"bios").unwrap();
        assert_eq!(std::fs::read(dir.join("scph5501.bin")).unwrap(), b"bios");
        assert!(have(&dir, &f));
        // A different size on the server means a different file: fetch it again.
        assert!(!have(&dir, &fw("scph5501.bin", 9, None)));
        assert!(have(&dir, &fw("scph5501.bin", 0, None)));

        assert!(keep(&dir, &fw("other.bin", 8, Some(&good)), b"tampered").is_err());
        assert!(!dir.join("other.bin").exists());
        // Names from the server never leave the folder.
        keep(&dir, &fw("../../evil.bin", 1, None), b"x").unwrap();
        assert!(!dir.parent().unwrap().join("evil.bin").exists());
        std::fs::remove_dir_all(dir).ok();
    }
}
