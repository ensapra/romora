//! RetroAchievements ROM hashes for cartridge consoles, the same way rcheevos makes them
//! (`src/rhash/hash_rom.c`), so a game can be matched to its achievement set by its exact
//! dump. Zipped ROMs are hashed by the file inside, as emulators see it.

use std::io::Read;
use std::path::Path;

use md5::{Digest, Md5};

use super::consoles::Hashing;

/// rcheevos hashes at most the first 64 MiB.
const MAX: u64 = 64 * 1024 * 1024;

/// The hash RetroAchievements knows this ROM by, lowercase hex. None for consoles matched
/// by title, or when the file cannot be read.
pub fn rom(path: &Path, hashing: Hashing) -> Option<String> {
    if hashing == Hashing::ByTitle {
        return None;
    }
    let data = read(path)?;
    Some(of(&data, hashing))
}

/// The ROM's bytes, up to the limit; the largest file inside a zip.
fn read(path: &Path) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let is_zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let mut data = Vec::new();
    if is_zip {
        let mut zip = zip::ZipArchive::new(file).ok()?;
        let biggest = (0..zip.len())
            .filter_map(|i| zip.by_index(i).ok().filter(|f| f.is_file()).map(|f| (i, f.size())))
            .max_by_key(|&(_, size)| size)?
            .0;
        zip.by_index(biggest).ok()?.take(MAX).read_to_end(&mut data).ok()?;
    } else {
        file.take(MAX).read_to_end(&mut data).ok()?;
    }
    Some(data)
}

/// The hash of ROM bytes for a console.
pub fn of(data: &[u8], hashing: Hashing) -> String {
    let skip = |n: usize| &data[n.min(data.len())..];
    let body: std::borrow::Cow<[u8]> = match hashing {
        Hashing::Nes if data.len() > 16 && (data.starts_with(b"NES\x1a") || data.starts_with(b"FDS\x1a")) => skip(16).into(),
        Hashing::Snes if data.len() % 0x2000 == 512 => skip(512).into(),
        Hashing::Pce if data.len() & 512 != 0 => skip(512).into(),
        Hashing::Lynx if data.len() > 64 && data.starts_with(b"LYNX\0") => skip(64).into(),
        Hashing::Atari7800 if data.len() > 128 && data.get(1..10) == Some(b"ATARI7800") => skip(128).into(),
        Hashing::N64 => n64_big_endian(data).into(),
        _ => data.into(),
    };
    let digest = Md5::digest(&body);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// N64 dumps come in three byte orders; rcheevos hashes the big-endian one.
fn n64_big_endian(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    match data.first() {
        // .v64: 16-bit words byte-swapped.
        Some(0x37) => out.chunks_exact_mut(2).for_each(|c| c.swap(0, 1)),
        // .n64: 32-bit words little-endian.
        Some(0x40) => out.chunks_exact_mut(4).for_each(|c| c.reverse()),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: &str = "d41d8cd98f00b204e9800998ecf8427e";

    #[test]
    fn drops_copier_headers() {
        let mut nes = b"NES\x1a".to_vec();
        nes.resize(16, 0);
        nes.extend_from_slice(b"game");
        assert_eq!(of(&nes, Hashing::Nes), of(b"game", Hashing::Whole));
        // No header: the whole file.
        assert_eq!(of(b"game", Hashing::Nes), of(b"game", Hashing::Whole));

        let mut snes = vec![0u8; 512];
        snes.extend(vec![1u8; 0x2000]);
        assert_eq!(of(&snes, Hashing::Snes), of(&vec![1u8; 0x2000], Hashing::Whole));
        assert_eq!(of(&vec![1u8; 0x2000], Hashing::Snes), of(&vec![1u8; 0x2000], Hashing::Whole));

        let mut a78 = vec![1u8];
        a78.extend_from_slice(b"ATARI7800");
        a78.resize(128, 0);
        a78.extend_from_slice(b"rom");
        assert_eq!(of(&a78, Hashing::Atari7800), of(b"rom", Hashing::Whole));
        assert_eq!(of(b"", Hashing::Whole), EMPTY);
    }

    #[test]
    fn n64_byte_orders_hash_the_same() {
        let z64 = [0x80, 0x37, 0x12, 0x40, 1, 2, 3, 4];
        let v64 = [0x37, 0x80, 0x40, 0x12, 2, 1, 4, 3];
        let n64 = [0x40, 0x12, 0x37, 0x80, 4, 3, 2, 1];
        let want = of(&z64, Hashing::Whole);
        assert_eq!(of(&z64, Hashing::N64), want);
        assert_eq!(of(&v64, Hashing::N64), want);
        assert_eq!(of(&n64, Hashing::N64), want);
    }

    #[test]
    fn hashes_files_and_zips() {
        let dir = std::env::temp_dir().join(format!("romora-ra-hash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("Game.gb");
        std::fs::write(&plain, b"rom bytes").unwrap();
        let want = of(b"rom bytes", Hashing::Whole);
        assert_eq!(rom(&plain, Hashing::Whole).as_deref(), Some(want.as_str()));
        assert_eq!(rom(&plain, Hashing::ByTitle), None);

        let zipped = dir.join("Game.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zipped).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("readme.txt", opts).unwrap();
        std::io::Write::write_all(&mut w, b"x").unwrap();
        w.start_file("Game.gb", opts).unwrap();
        std::io::Write::write_all(&mut w, b"rom bytes").unwrap();
        w.finish().unwrap();
        assert_eq!(rom(&zipped, Hashing::Whole).as_deref(), Some(want.as_str()));
        assert_eq!(rom(&dir.join("missing.gb"), Hashing::Whole), None);
        std::fs::remove_dir_all(dir).ok();
    }
}
