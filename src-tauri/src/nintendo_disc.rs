//! GameCube and Wii disc images: their header (game ID first) and memory card region, on
//! every platform (save folders use the region; desktop recomps also identify dumps by it).

use std::io::Read;
use std::path::Path;

/// The header of a GameCube or Wii disc (its game ID first), in a plain image (ISO, GCM, NKit)
/// or a compressed one: RVZ and WIA keep a copy after their own 0x58 bytes of header, CISO
/// starts the disc after a 0x8000-byte block map. `bytes` is the start of the file.
pub fn header(path: &Path, bytes: &[u8]) -> Option<Vec<u8>> {
    let is_disc = |h: &[u8]| h.get(0x1c..0x20) == Some(b"\xc2\x33\x9f\x3d") || h.get(0x18..0x1c) == Some(b"\x5d\x1c\x9e\xa3");
    let header = match bytes.get(..4)? {
        b"RVZ\x01" | b"WIA\x01" => bytes.get(0x58..)?.to_vec(),
        b"CISO" => {
            let mut file = std::fs::File::open(path).ok()?;
            std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(0x8000)).ok()?;
            let mut header = Vec::new();
            file.take(0x20).read_to_end(&mut header).ok()?;
            header
        }
        _ => bytes.to_vec(),
    };
    is_disc(&header).then_some(header)
}

/// The memory card region folder of a GameCube or Wii disc (`USA`, `EUR`, `JAP`), from its
/// game ID's fourth letter as Dolphin and Dusklight name them. None when it isn't such a disc.
pub fn region(path: &Path) -> Option<&'static str> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(0x100).read_to_end(&mut bytes).ok()?;
    let id = header(path, &bytes)?;
    let letter = *id.get(3)?;
    id[..6].iter().all(u8::is_ascii_alphanumeric).then_some(match letter {
        b'P' => "EUR",
        b'J' => "JAP",
        _ => "USA",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamecube_region_is_read_from_plain_and_compressed_discs() {
        let dir = std::env::temp_dir().join(format!("romora-disc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut header = vec![0u8; 0x20];
        header[..6].copy_from_slice(b"GZ2P01");
        header[0x1c..0x20].copy_from_slice(b"\xc2\x33\x9f\x3d");
        let iso = dir.join("tp.iso");
        std::fs::write(&iso, &header).unwrap();
        assert_eq!(region(&iso), Some("EUR"));
        let mut rvz = b"RVZ\x01".to_vec();
        rvz.resize(0x58, 0);
        rvz.extend_from_slice(&header);
        rvz[0x58 + 3] = b'J';
        let path = dir.join("tp.rvz");
        std::fs::write(&path, &rvz).unwrap();
        assert_eq!(region(&path), Some("JAP"));
        let mut ciso = b"CISO".to_vec();
        ciso.resize(0x8000, 0);
        ciso.extend_from_slice(&header);
        ciso[0x8000 + 3] = b'E';
        let path = dir.join("tp.ciso");
        std::fs::write(&path, &ciso).unwrap();
        assert_eq!(region(&path), Some("USA"));
        let other = dir.join("other.zip");
        std::fs::write(&other, b"PK\x03\x04 not a disc").unwrap();
        assert_eq!(region(&other), None);
    }
}
