//! Synthetic images containing only test text and headers; no original game data.
fn le32(bytes: &mut [u8], at: usize, value: u32) { bytes[at..at + 4].copy_from_slice(&value.to_le_bytes()); }
fn le64(bytes: &mut [u8], at: usize, value: u64) { bytes[at..at + 8].copy_from_slice(&value.to_le_bytes()); }
fn both16(bytes: &mut [u8], at: usize, value: u16) { bytes[at..at + 2].copy_from_slice(&value.to_le_bytes()); bytes[at + 2..at + 4].copy_from_slice(&value.to_be_bytes()); }
fn both32(bytes: &mut [u8], at: usize, value: u32) { le32(bytes, at, value); bytes[at + 4..at + 8].copy_from_slice(&value.to_be_bytes()); }

fn directory(name: &[u8], sector: u32, length: u32, is_dir: bool) -> Vec<u8> {
    let size = (33 + name.len() + 1) & !1;
    let mut bytes = vec![0; size]; bytes[0] = size as u8;
    both32(&mut bytes, 2, sector); both32(&mut bytes, 10, length);
    bytes[18..25].copy_from_slice(&[126, 1, 1, 0, 0, 0, 0]);
    bytes[25] = if is_dir { 2 } else { 0 }; both16(&mut bytes, 28, 1);
    bytes[32] = name.len() as u8; bytes[33..33 + name.len()].copy_from_slice(name);
    bytes
}

pub fn iso() -> Vec<u8> {
    let mut bytes = vec![0; 24 * 2048];
    let pvd = &mut bytes[16 * 2048..17 * 2048];
    pvd[0] = 1; pvd[1..6].copy_from_slice(b"CD001"); pvd[6] = 1;
    pvd[8..72].fill(b' '); both32(pvd, 80, 24); both16(pvd, 120, 1); both16(pvd, 124, 1); both16(pvd, 128, 2048);
    pvd[156..190].copy_from_slice(&directory(&[0], 20, 2048, true));
    pvd[190..813].fill(b' ');
    for at in [813, 830, 847, 864] { pvd[at..at + 16].copy_from_slice(b"2026010100000000"); }
    pvd[881] = 1;
    let end = &mut bytes[17 * 2048..18 * 2048]; end[0] = 255; end[1..6].copy_from_slice(b"CD001"); end[6] = 1;
    let mut root = Vec::new(); root.extend(directory(&[0], 20, 2048, true)); root.extend(directory(&[1], 20, 2048, true)); root.extend(directory(b"HELLO.TXT;1", 21, 5, false));
    bytes[20 * 2048..20 * 2048 + root.len()].copy_from_slice(&root); bytes[21 * 2048..21 * 2048 + 5].copy_from_slice(b"hello");
    bytes
}

pub fn xbox() -> Vec<u8> {
    let mut bytes = vec![0; 36 * 2048];
    let volume = xdvdfs::layout::VolumeDescriptor::new(xdvdfs::layout::DirectoryEntryTable::new(23, 33)).serialize::<std::io::Error>().unwrap();
    bytes[32 * 2048..32 * 2048 + volume.len()].copy_from_slice(&volume);
    let entry = &mut bytes[33 * 2048..34 * 2048]; le32(entry, 4, 34); le32(entry, 8, 5); entry[13] = 9; entry[14..23].copy_from_slice(b"HELLO.TXT");
    bytes[34 * 2048..34 * 2048 + 5].copy_from_slice(b"hello"); bytes
}

pub fn nup() -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let packages = 2; let dirs = 2; let files = 1;
    let dir_start = 0x30 + packages * 0x40; let file_start = dir_start + dirs * 0x18; let children = file_start + files * 0x50; let pool = children + 8;
    let toc_size = pool + 9; let blob = (128 + toc_size + 15) & !15;
    let mut bytes = vec![0; blob + 0x60];
    bytes[..4].copy_from_slice(b"NUP\x01"); bytes[4..6].copy_from_slice(&128u16.to_le_bytes()); bytes[6..8].copy_from_slice(&1u16.to_le_bytes());
    le64(&mut bytes, 8, 128); le64(&mut bytes, 16, toc_size as u64); le64(&mut bytes, 0x38, blob as u64); le64(&mut bytes, 0x40, (blob + 0x60) as u64); le32(&mut bytes, 0x48, packages as u32);
    let mut main = vec![0; 0x60]; main[..4].copy_from_slice(b"NSO0"); main[0x40..0x60].fill(0xab);
    let toc = &mut bytes[128..128 + toc_size]; toc[..4].copy_from_slice(b"TOC\x01"); le32(toc, 4, packages as u32); le64(toc, 8, dirs as u64); le64(toc, 16, files as u64); le64(toc, 24, pool as u64); le64(toc, 32, 9);
    for index in 0..packages {
        let at = 0x30 + index * 0x40; le64(toc, at, 0x0100000000000000 + index as u64 * 0x800); le32(toc, at + 8, 0); le32(toc, at + 12, 1); le32(toc, at + 16, u32::MAX); le32(toc, at + 20, index as u32); toc[at + 24] = index as u8;
    }
    le32(toc, dir_start + 12, 1);
    le32(toc, dir_start + 0x18 + 4, 5); le32(toc, dir_start + 0x18 + 8, 1); le32(toc, dir_start + 0x18 + 12, 1);
    le32(toc, file_start, 5); le32(toc, file_start + 4, 4); le64(toc, file_start + 8, main.len() as u64); le64(toc, file_start + 16, blob as u64); le64(toc, file_start + 24, main.len() as u64); toc[file_start + 32..file_start + 64].copy_from_slice(&Sha256::digest(&main));
    le32(toc, children, 1); le32(toc, children + 4, 2); toc[pool..pool + 9].copy_from_slice(b"exefsmain");
    let hash = Sha256::digest(&*toc); bytes[0x18..0x38].copy_from_slice(&hash); bytes[blob..].copy_from_slice(&main); bytes
}
