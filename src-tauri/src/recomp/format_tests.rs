use std::path::PathBuf;
use sha2::Digest;

fn temp() -> PathBuf {
    let path = std::env::temp_dir().join(format!("romora-format-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&path).unwrap(); path
}

#[test]
fn cue_reads_index01_data_after_an_audio_track() {
    let root = temp();
    let mut mixed = vec![0; 2 * 2048]; mixed.extend(super::fixtures::iso());
    std::fs::write(root.join("mixed.bin"), mixed).unwrap();
    std::fs::write(root.join("disc.cue"), "FILE \"mixed.bin\" BINARY\n TRACK 01 AUDIO\n INDEX 01 00:00:00\n TRACK 02 MODE1/2048\n INDEX 01 00:00:02\n").unwrap();
    assert_eq!(super::disc::read_file(&root.join("disc.cue"), "iso9660", "HELLO.TXT", 16).unwrap(), b"hello");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn gdi_honors_byte_offsets_and_m3u_resolves_nested_sheets() {
    let root = temp();
    let mut image = vec![0; 2048]; image.extend(super::fixtures::iso());
    std::fs::write(root.join("track 03.iso"), image).unwrap();
    std::fs::write(root.join("disc.gdi"), "1\n3 45000 4 2048 \"track 03.iso\" 2048\n").unwrap();
    std::fs::write(root.join("set.m3u"), "# discs\ndisc.gdi\n").unwrap();
    assert_eq!(super::disc::read_file(&root.join("set.m3u"), "iso9660", "HELLO.TXT", 16).unwrap(), b"hello");
    assert_eq!(super::disc::delivery_path(&root.join("set.m3u")).unwrap(), root.join("set.m3u"));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn identity_prefixes_are_limited_to_gamecube_and_wii_style_ids() {
    assert!(super::identity::id_matches("GZLE01", "GZLE"));
    assert!(!super::identity::id_matches("CUSA12345", "CUSA"));
    assert!(!super::identity::id_matches("454107EC", "4541"));
}

fn set_pkg(bytes: &mut [u8], index: usize, title: u64, version: u32, kind: u8, exefs: u32) {
    let at = 128 + 0x30 + index * 0x40;
    bytes[at..at + 8].copy_from_slice(&title.to_le_bytes());
    bytes[at + 12..at + 16].copy_from_slice(&exefs.to_le_bytes());
    bytes[at + 20..at + 24].copy_from_slice(&version.to_le_bytes());
    bytes[at + 24] = kind;
    let size = u64::from_le_bytes(bytes[16..24].try_into().unwrap()) as usize;
    let hash = sha2::Sha256::digest(&bytes[128..128 + size]);
    bytes[24..56].copy_from_slice(&hash);
}

#[test]
fn nup_relationships_ignore_unrelated_titles_and_count_related_addons() {
    let root = temp(); let path = root.join("set.nup");
    let mut bytes = super::fixtures::nup();
    let base = 0x0100_0000_0000_0000;

    // Standalone update with a higher version but unrelated title and unusable ExeFS cannot hijack build-ID selection.
    set_pkg(&mut bytes, 1, base + 0x2000, 99, 1, u32::MAX);
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(super::nup::title_table(&path).unwrap(), (false, 0));
    assert_eq!(super::nup::read(&path).unwrap().build_id, "ab".repeat(32));

    // Related addon title IDs occupy the base title's +0x1000 range; reserved addon-update records do not count.
    set_pkg(&mut bytes, 1, base + 0x1000, 1, 2, u32::MAX);
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(super::nup::title_table(&path).unwrap(), (false, 1));
    set_pkg(&mut bytes, 1, base + 0x1000, 1, 3, u32::MAX);
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(super::nup::title_table(&path).unwrap(), (false, 0));

    // Package inclusion comes from a verified TOC even when the payload is damaged.
    bytes = super::fixtures::nup(); let blob = u64::from_le_bytes(bytes[0x38..0x40].try_into().unwrap()) as usize;
    bytes[blob] ^= 0xff; std::fs::write(&path, &bytes).unwrap();
    assert_eq!(super::nup::title_table(&path).unwrap(), (true, 0));
    assert!(super::nup::read(&path).is_err());
    std::fs::remove_dir_all(root).unwrap();
}
