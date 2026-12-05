//! Read the NUP v1 TOC and newest program's build ID, following a55uka/nup SPEC.md.
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use sha2::{Digest, Sha256};

fn part(bytes: &[u8], at: usize, len: usize) -> Result<&[u8], String> { bytes.get(at..at.checked_add(len).ok_or("NUP offset overflow")?).ok_or("NUP record is out of bounds".into()) }
fn u32le(bytes: &[u8], at: usize) -> Result<u32, String> { Ok(u32::from_le_bytes(part(bytes, at, 4)?.try_into().unwrap())) }
fn u64le(bytes: &[u8], at: usize) -> Result<u64, String> { Ok(u64::from_le_bytes(part(bytes, at, 8)?.try_into().unwrap())) }
fn size(value: u64) -> Result<usize, String> { value.try_into().map_err(|_| "NUP offset is too large".into()) }

pub struct Info { pub build_id: String, pub update: bool, pub dlc_count: usize }

fn packages_related_base(toc: &[u8], count: usize, title_id: u64, base_id: u64) -> bool {
    (0..count).any(|i| {
        let at = 0x30 + i * 0x40;
        let kind = toc.get(at + 0x18).copied();
        let id = u64le(toc, at).ok();
        kind == Some(0) && id == Some(base_id) && (title_id == base_id || title_id == base_id + 0x800)
    })
}

#[derive(Clone, Debug)]
struct Package { title_id: u64, version: u32, kind: u8, exefs: u32 }

/// Read package relationships from the checked TOC without decompressing any payloads.
pub fn title_table(path: &Path) -> Result<(bool, usize), String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    let mut header = [0u8; 128]; file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..4] != b"NUP\x01" || u32le(&header, 0x4c)? != 0 { return Err("Unsupported NUP header".into()); }
    let header_size = u16::from_le_bytes(header[4..6].try_into().unwrap()) as u64;
    let toc_offset = u64le(&header, 8)?; let toc_size = u64le(&header, 16)?; let blob = u64le(&header, 0x38)?;
    let count = u32le(&header, 0x48)? as usize;
    if header_size < 128 || toc_offset != header_size || toc_size > 64 * 1024 * 1024 || blob % 16 != 0 || toc_offset.checked_add(toc_size).is_none_or(|end| end > blob) || blob > length || u64le(&header, 0x40)? != length || count == 0 || count > 4096 { return Err("Invalid NUP layout".into()); }
    file.seek(SeekFrom::Start(toc_offset)).map_err(|e| e.to_string())?;
    let mut toc = vec![0; size(toc_size)?]; file.read_exact(&mut toc).map_err(|e| e.to_string())?;
    if Sha256::digest(&toc).as_slice() != &header[0x18..0x38] { return Err("NUP table checksum does not match".into()); }
    if part(&toc, 0, 4)? != b"TOC\x01" || u32le(&toc, 4)? as usize != count { return Err("Invalid NUP table".into()); }
    let packages: Vec<Package> = (0..count).map(|i| {
        let r = part(&toc, 0x30 + i * 0x40, 0x40)?;
        let kind = r[0x18];
        if kind > 4 { return Err("Unknown NUP package kind".into()); }
        Ok(Package { title_id: u64le(r, 0)?, exefs: u32le(r, 0x0c)?, version: u32le(r, 0x14)?, kind })
    }).collect::<Result<_, String>>()?;
    let bases: Vec<_> = packages.iter().filter(|p| p.kind == 0).collect();
    let mut update = false; let mut dlc = std::collections::BTreeSet::new();
    for base in &bases {
        let base_id = base.title_id & !0xfff;
        update |= packages.iter().any(|p| p.kind == 1 && p.version > base.version && (p.title_id == base.title_id || p.title_id == base_id + 0x800));
        for p in &packages {
            if p.kind == 2 && (base_id + 0x1000..base_id + 0x2000).contains(&p.title_id) { dlc.insert(p.title_id); }
        }
    }
    // Update-only NUPs mark every update as standalone; those still count as included updates.
    if bases.is_empty() { update = packages.iter().any(|p| p.kind == 1); }
    Ok((update, dlc.len()))
}

pub fn title_ids(path: &Path) -> Result<Vec<String>, String> {
    let _ = title_table(path)?;
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    let mut header = [0u8; 128]; file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..4] != b"NUP\x01" { return Err("Unsupported NUP header".into()); }
    let offset = u64le(&header, 8)?; let len = u64le(&header, 16)?; let count = u32le(&header, 0x48)? as usize;
    if count == 0 || count > 4096 || len > 64 * 1024 * 1024 || offset.checked_add(len).is_none_or(|end| end > length) { return Err("Invalid NUP layout".into()); }
    file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut toc = vec![0; size(len)?]; file.read_exact(&mut toc).map_err(|e| e.to_string())?;
    if Sha256::digest(&toc).as_slice() != &header[0x18..0x38] || part(&toc, 0, 4)? != b"TOC\x01" || u32le(&toc, 4)? as usize != count { return Err("Invalid NUP table".into()); }
    let mut ids = std::collections::BTreeSet::new();
    for i in 0..count {
        let record = part(&toc, 0x30 + i * 0x40, 0x40)?;
        if matches!(record[0x18], 0 | 1) { ids.insert(format!("{:016X}", u64le(record, 0)?)); }
    }
    Ok(ids.into_iter().collect())
}

pub fn read(path: &Path) -> Result<Info, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    let mut header = [0u8; 128]; file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..4] != b"NUP\x01" || u32le(&header, 0x4c)? != 0 { return Err("Unsupported NUP header".into()); }
    let header_size = u16::from_le_bytes(header[4..6].try_into().unwrap()) as u64;
    let toc_offset = u64le(&header, 8)?; let toc_size = u64le(&header, 16)?; let blob = u64le(&header, 0x38)?;
    let packages = u32le(&header, 0x48)? as usize;
    if header_size < 128 || toc_offset != header_size || toc_size > 64 * 1024 * 1024 || blob % 16 != 0 || toc_offset.checked_add(toc_size).is_none_or(|end| end > blob) || blob > length || u64le(&header, 0x40)? != length || packages == 0 || packages > 4096 { return Err("Invalid NUP layout".into()); }
    file.seek(SeekFrom::Start(toc_offset)).map_err(|e| e.to_string())?;
    let mut toc = vec![0; size(toc_size)?]; file.read_exact(&mut toc).map_err(|e| e.to_string())?;
    if Sha256::digest(&toc).as_slice() != &header[0x18..0x38] { return Err("NUP table checksum does not match".into()); }
    if part(&toc, 0, 4)? != b"TOC\x01" || u32le(&toc, 4)? as usize != packages { return Err("Invalid NUP table".into()); }
    let dirs = size(u64le(&toc, 8)?)?; let files = size(u64le(&toc, 16)?)?;
    let pool = size(u64le(&toc, 24)?)?; let pool_size = size(u64le(&toc, 32)?)?;
    part(&toc, pool, pool_size)?;
    let directory_start = 0x30usize.checked_add(packages.checked_mul(0x40).ok_or("NUP package overflow")?).ok_or("NUP package overflow")?;
    let file_start = directory_start.checked_add(dirs.checked_mul(0x18).ok_or("NUP directory overflow")?).ok_or("NUP directory overflow")?;
    let children = file_start.checked_add(files.checked_mul(0x50).ok_or("NUP file overflow")?).ok_or("NUP file overflow")?;
    if children > pool { return Err("NUP arrays overlap the string pool".into()); }
    let (update, dlc_count) = title_table(path)?;
    let mut candidate = None;
    for index in 0..packages {
        let record = part(&toc, 0x30 + index * 0x40, 0x40)?;
        let kind = record[0x18]; let version = u32le(record, 0x14)?;
        if kind >= 5 { return Err("Unknown NUP package kind".into()); }
        let title_id = u64le(record, 0)?;
        let base_id = title_id & !0xfff;
        let related = kind == 0 || (kind == 1 && packages_related_base(&toc, packages, title_id, base_id));
        let exefs = u32le(record, 0x0c)? as usize;
        if related && exefs != u32::MAX as usize && candidate.is_none_or(|(v, _, _)| version >= v) { candidate = Some((version, exefs, kind)); }
    }
    let (_, exefs, _) = candidate.ok_or("NUP has no executable program")?;
    if exefs >= dirs { return Err("NUP ExeFS directory is out of bounds".into()); }
    let directory = part(&toc, directory_start + exefs * 0x18, 0x18)?;
    let first = u32le(directory, 8)? as usize; let count = u32le(directory, 12)? as usize;
    let child_end = first.checked_add(count).and_then(|v| v.checked_mul(4)).and_then(|v| children.checked_add(v)).ok_or("NUP child overflow")?;
    if child_end > pool { return Err("NUP child entries overlap the string pool".into()); }
    for i in first..first + count {
        let node = u32le(&toc, children + i * 4)? as usize;
        if node < dirs { continue; }
        let index = node - dirs;
        if index >= files { return Err("NUP file node is out of bounds".into()); }
        let record = part(&toc, file_start + index * 0x50, 0x50)?;
        let name = u32le(record, 0)? as usize; let name_size = u32le(record, 4)? as usize;
        if name.checked_add(name_size).is_none_or(|v| v > pool_size) { return Err("NUP filename is out of bounds".into()); }
        if part(&toc, pool + name, name_size)? != b"main" { continue; }
        let unpacked = u64le(record, 8)?; let offset = u64le(record, 16)?; let stored = u64le(record, 24)?;
        if unpacked > 256 * 1024 * 1024 || unpacked < 0x60 || offset < blob || offset % 16 != 0 || offset.checked_add(stored).is_none_or(|end| end > length) || record[0x41] != 0 { return Err("Invalid NUP main extent".into()); }
        file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        let input = (&mut file).take(stored);
        let mut reader: Box<dyn Read + '_> = match record[0x40] {
            0 if stored == unpacked => Box::new(input),
            1 => Box::new(ruzstd::decoding::StreamingDecoder::new(input).map_err(|e| e.to_string())?),
            _ => return Err("Unsupported NUP extent codec".into()),
        };
        let mut hash = Sha256::new(); let mut prefix = Vec::with_capacity(0x60); let mut total = 0u64; let mut buffer = [0u8; 65536];
        loop {
            let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 { break; }
            total = total.checked_add(n as u64).ok_or("NUP decoded size overflow")?;
            if total > unpacked { return Err("NUP program is larger than its declared size".into()); }
            hash.update(&buffer[..n]);
            if prefix.len() < 0x60 { let take = (0x60 - prefix.len()).min(n); prefix.extend_from_slice(&buffer[..take]); }
        }
        drop(reader);
        if file.stream_position().map_err(|e| e.to_string())? != offset + stored { return Err("NUP program extent has trailing or unread data".into()); }
        if total != unpacked || hash.finalize().as_slice() != part(record, 0x20, 32)? { return Err("NUP program checksum does not match".into()); }
        if !prefix.starts_with(b"NSO0") && prefix.get(0x10..0x14) != Some(b"NRO0") { return Err("NUP main has no supported executable header".into()); }
        return Ok(Info { build_id: prefix[0x40..0x60].iter().map(|b| format!("{b:02x}")).collect(), update, dlc_count });
    }
    Err("NUP ExeFS has no main executable".into())
}
