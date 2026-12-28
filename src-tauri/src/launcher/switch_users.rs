//! The users of a Switch emulator of the yuzu family (Eden, Eglantine, Lichii): `profiles.dat`,
//! as their `profile_manager.cpp` reads it. A game's save folder is named after the user, whom
//! the emulator makes with a random id when it first starts.

use std::path::Path;

/// 0x10 bytes, then 8 users of 0xC8: the id twice, a time, a 32-byte name and settings.
const SIZE: usize = 0x650;
const USERS: usize = 0x10;
const USER: usize = 0xc8;
const NAME: usize = 0x28;

/// The save folder name of the first user, or None when there is none.
pub fn first(profiles: &Path) -> Option<String> {
    let data = std::fs::read(profiles).ok().filter(|d| d.len() >= SIZE)?;
    let id = data[USERS..SIZE].chunks_exact(USER).map(|u| &u[..16]).find(|id| id.iter().any(|b| *b != 0))?;
    // Two 64-bit numbers, the second one first.
    Some(id.iter().rev().map(|b| format!("{b:02X}")).collect())
}

/// Makes the file with one user when the emulator has none: the one whose save `folder` is
/// already there, else a new one. A file that is there is never touched.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub fn make(profiles: &Path, folder: Option<&str>) -> Result<(), String> {
    if profiles.exists() {
        return Ok(());
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let seed = format!("{now} {} {}", std::process::id(), profiles.display());
    let hash = crate::save_files::sha256(seed.as_bytes());
    let bytes = |hex: &str| -> Vec<u8> { (0..16).filter_map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect() };
    let theirs = folder.filter(|f| f.len() == 32).map(bytes).filter(|id| id.len() == 16 && id.iter().any(|b| *b != 0));
    let id = theirs.map(|id| id.into_iter().rev().collect()).unwrap_or_else(|| {
        let mut id = bytes(&hash);
        id[0] |= 1; // all zeros means no user
        id
    });
    let mut data = vec![0u8; SIZE];
    data[USERS..USERS + 16].copy_from_slice(&id);
    data[USERS + 16..USERS + 32].copy_from_slice(&id);
    data[USERS + NAME..USERS + NAME + 6].copy_from_slice(b"Player");
    crate::save_files::write(profiles, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_user_names_the_save_folder() {
        let dir = std::env::temp_dir().join(format!("romora-switch-users-{}", std::process::id()));
        let file = dir.join("su/avators/profiles.dat");
        assert_eq!(first(&file), None);
        let mut data = vec![0u8; SIZE];
        // The second place: the first user was deleted.
        let id: Vec<u8> = (1..=16).collect();
        data[USERS + USER..USERS + USER + 16].copy_from_slice(&id);
        crate::save_files::write(&file, &data).unwrap();
        assert_eq!(first(&file).unwrap(), "100F0E0D0C0B0A090807060504030201");
        make(&file, None).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), data, "never touches the emulator's own");
        std::fs::remove_file(&file).unwrap();
        make(&file, Some("0123456789ABCDEF0123456789ABCDEF")).unwrap();
        assert_eq!(first(&file).unwrap(), "0123456789ABCDEF0123456789ABCDEF", "the user whose saves are there");
        std::fs::remove_file(&file).unwrap();
        make(&file, None).unwrap();
        let made = first(&file).unwrap();
        assert!(made.len() == 32 && made.chars().any(|c| c != '0'));
        assert_eq!(std::fs::metadata(&file).unwrap().len(), SIZE as u64);
        std::fs::remove_dir_all(dir).ok();
    }
}
