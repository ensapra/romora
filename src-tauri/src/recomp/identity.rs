//! Identify dumps by their headers or filesystem metadata, never by the filename.
use std::io::Read;
use std::path::Path;
use super::{disc, paths::relative};

fn prefix(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new(); file.take(limit as u64).read_to_end(&mut bytes).map_err(|e| e.to_string())?; Ok(bytes)
}
fn ascii(bytes: &[u8]) -> Option<String> {
    (!bytes.is_empty() && bytes.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')).then(|| String::from_utf8_lossy(bytes).into_owned())
}
fn u32le(bytes: &[u8], offset: usize) -> Option<usize> { Some(u32::from_le_bytes(bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?) as usize) }

fn sfo(bytes: &[u8]) -> Option<String> {
    if bytes.get(..4)? != b"\0PSF" { return None; }
    let keys = u32le(bytes, 8)?; let data = u32le(bytes, 12)?; let count = u32le(bytes, 16)?.min(4096);
    for i in 0..count {
        let entry = 20 + i * 16;
        let key = u16::from_le_bytes(bytes.get(entry..entry + 2)?.try_into().ok()?) as usize;
        let key = bytes.get(keys.checked_add(key)?..)?.split(|b| *b == 0).next()?;
        if key == b"TITLE_ID" || key == b"DISC_ID" {
            let offset = data.checked_add(u32le(bytes, entry + 12)?)?;
            let value = bytes.get(offset..)?.split(|b| *b == 0).next()?;
            return ascii(value);
        }
    }
    None
}

fn xex(bytes: &[u8]) -> Option<String> {
    if bytes.get(..4)? != b"XEX2" { return None; }
    let count = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?).min(4096) as usize;
    for i in 0..count {
        let at = 24 + i * 8;
        let key = u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?);
        if key == 0x00040006 {
            let offset = u32::from_be_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
            let id = bytes.get(offset.checked_add(12)?..offset.checked_add(16)?)?;
            return Some(id.iter().map(|b| format!("{b:02X}")).collect());
        }
    }
    None
}

fn npdm(bytes: &[u8]) -> Option<String> {
    if bytes.get(..4)? != b"META" { return None; }
    let aci = u32le(bytes, 0x70)?;
    if bytes.get(aci..aci.checked_add(4)?)? != b"ACI0" { return None; }
    let id = u64::from_le_bytes(bytes.get(aci.checked_add(0x10)?..aci.checked_add(0x18)?)?.try_into().ok()?);
    (id != 0).then(|| format!("{id:016X}"))
}

fn wiiu_xml(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let start = text.find("<title_id")?;
    let close = text[start..].find('>')? + start + 1;
    let end = text[close..].find("</title_id>")? + close;
    let value = text[close..end].trim();
    (value.len() == 16 && value.bytes().all(|b| b.is_ascii_hexdigit())).then(|| value.to_ascii_uppercase())
}

fn serial(bytes: &[u8]) -> Option<String> {
    // PlayStation BOOT/BOOT2 names have four letters, three digits, a dot and two digits.
    bytes.windows(11).find_map(|v| {
        if v[..4].iter().all(u8::is_ascii_alphabetic) && matches!(v[4], b'_' | b'-') && v[5..8].iter().all(u8::is_ascii_digit) && v[8] == b'.' && v[9..].iter().all(u8::is_ascii_digit) {
            Some(format!("{}-{}{}", String::from_utf8_lossy(&v[..4]).to_ascii_uppercase(), String::from_utf8_lossy(&v[5..8]), String::from_utf8_lossy(&v[9..])))
        } else { None }
    })
}

/// The header of a GameCube or Wii disc (its game ID first), in a plain image (ISO, GCM, NKit)
/// or a compressed one: RVZ and WIA keep a copy after their own 0x58 bytes of header, CISO
/// starts the disc after a 0x8000-byte block map.
fn nintendo_disc_header(path: &Path, bytes: &[u8]) -> Option<Vec<u8>> {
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
pub fn disc_region(path: &Path) -> Option<&'static str> {
    let id = ids(path).ok()?.into_iter().find(|id| id.len() == 6)?;
    Some(match id.as_bytes()[3] {
        b'P' => "EUR",
        b'J' => "JAP",
        _ => "USA",
    })
}

pub fn ids(path: &Path) -> Result<Vec<String>, String> {
    if path.is_dir() {
        let cnf = relative(path, "SYSTEM.CNF")?;
        if cnf.is_file() { if let Some(id) = serial(&prefix(&cnf, 65536)?) { return Ok(vec![id]); } }
        let boot = relative(path, "sys/boot.bin")?;
        if boot.is_file() { return ids(&boot); }
        for name in ["PARAM.SFO", "param.sfo", "PS3_GAME/PARAM.SFO", "sce_sys/param.sfo"] {
            let file = relative(path, name)?;
            if file.is_file() { if let Some(id) = sfo(&prefix(&file, 2 * 1024 * 1024)?) { return Ok(vec![id]); } }
        }
        // PS5 uses JSON metadata rather than a PARAM.SFO.
        let file = relative(path, "sce_sys/param.json")?;
        if file.is_file() {
            let bytes = prefix(&file, 1024 * 1024)?;
            if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                if let Some(id) = value.get("titleId").or_else(|| value.get("title_id")).and_then(|v| v.as_str()) {
                    if let Some(id) = ascii(id.as_bytes()) { return Ok(vec![id]); }
                }
            }
        }
        let file = relative(path, "default.xex")?;
        if file.is_file() { if let Some(id) = xex(&prefix(&file, 2 * 1024 * 1024)?) { return Ok(vec![id]); } }
        for name in ["meta/meta.xml", "code/app.xml"] {
            let file = relative(path, name)?;
            if file.is_file() { if let Some(id) = wiiu_xml(&prefix(&file, 1024 * 1024)?) { return Ok(vec![id]); } }
        }
        for name in ["exefs/main.npdm", "base/exefs/main.npdm"] {
            let file = relative(path, name)?;
            if file.is_file() { if let Some(id) = npdm(&prefix(&file, 2 * 1024 * 1024)?) { return Ok(vec![id]); } }
        }
        return Err("Could not read a supported game ID from this folder".into());
    }
    let mut bytes = prefix(path, 4096)?;
    if bytes.starts_with(b"\x37\x80\x40\x12") { bytes.chunks_exact_mut(2).for_each(|c| c.swap(0, 1)); }
    else if bytes.starts_with(b"\x40\x12\x37\x80") { bytes.chunks_exact_mut(4).for_each(|c| c.reverse()); }
    if bytes.starts_with(b"\x80\x37\x12\x40") { return ascii(bytes.get(0x3b..0x3f).unwrap_or_default()).map(|id| vec![id]).ok_or("Invalid N64 game code".into()); }
    if let Some(header) = nintendo_disc_header(path, &bytes) { return ascii(header.get(..6).unwrap_or_default()).map(|id| vec![id]).ok_or("Invalid disc ID".into()); }
    if bytes.get(0xb2) == Some(&0x96) { return ascii(bytes.get(0xac..0xb0).unwrap_or_default()).map(|id| vec![id]).ok_or("Invalid GBA game code".into()); }
    // The DS header contains the Nintendo logo at 0xc0, beginning with these bytes.
    if bytes.get(0xc0..0xc4) == Some(b"\x24\xff\xae\x51") { return ascii(bytes.get(0x0c..0x10).unwrap_or_default()).map(|id| vec![id]).ok_or("Invalid DS game code".into()); }
    if bytes.starts_with(b"CON ") || bytes.starts_with(b"LIVE") || bytes.starts_with(b"PIRS") {
        let id = bytes.get(0x360..0x364).ok_or("Truncated Xbox package")?;
        return Ok(vec![id.iter().map(|b| format!("{b:02X}")).collect()]);
    }
    if let Some(id) = xex(&bytes) { return Ok(vec![id]); }
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("nup")) { return super::nup::title_ids(path); }
    for name in ["SYSTEM.CNF", "SYSTEM.CNF;1"] {
        if let Ok(bytes) = disc::read_file(path, "iso9660", name, 65536) { if let Some(id) = serial(&bytes) { return Ok(vec![id]); } }
    }
    if let Ok(bytes) = disc::read_file(path, "xdvdfs", "default.xex", 2 * 1024 * 1024) { if let Some(id) = xex(&bytes) { return Ok(vec![id]); } }
    Err("Could not read a supported game ID from this copy".into())
}

pub fn build_id(path: &Path) -> Result<String, String> {
    if !path.is_dir() { return Ok(super::nup::read(path)?.build_id); }
    let bytes = prefix(&relative(path, "exefs/main")?, 0x60)?;
    if !bytes.starts_with(b"NSO0") && bytes.get(0x10..0x14) != Some(b"NRO0") { return Err("exefs/main has no NSO or NRO header".into()); }
    Ok(bytes.get(0x40..0x60).ok_or("Truncated build ID")?.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn id_matches(actual: &str, expected: &str) -> bool {
    fn normalized(s: &str) -> String { s.chars().filter(char::is_ascii_alphanumeric).flat_map(char::to_uppercase).collect() }
    let actual = normalized(actual); let expected = normalized(expected);
    actual == expected || (actual.len() == 6 && expected.len() == 4 && actual[..4].bytes().all(|b| b.is_ascii_alphabetic()) && actual[4..].bytes().all(|b| b.is_ascii_digit()) && actual.starts_with(&expected))
}
