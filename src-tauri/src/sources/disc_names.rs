//! What a disc game is called, from the code on its disc: `SLUS-20312.iso` is
//! `Final Fantasy X (USA)` whatever the file is named. For PlayStation, PlayStation 2, GameCube
//! and Wii games whose file name finds no cover.
//!
//! The names come from libretro's database, one Redump list per console, downloaded the first
//! time a game of that console needs it and kept in the cache folder. libretro names its box art
//! by the same lists, so the name found is the picture's file name, region included.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::library::Library;
use crate::locks::MutexExt;

const LISTS: &str = "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/redump/";
/// The largest list (PlayStation 2) is about 4 MB.
const MAX_LIST: usize = 24 * 1024 * 1024;
/// New games are rare on these consoles.
const LIST_TTL: Duration = Duration::from_secs(60 * 24 * 60 * 60);
/// Names tried per game: a code shared by several revisions has one name for each.
const MAX_NAMES: usize = 3;

/// Dump names by disc code.
type Names = HashMap<String, Vec<String>>;

static LOADED: Mutex<Option<HashMap<&'static str, Arc<Names>>>> = Mutex::new(None);
/// One list download at a time, so a page of games asks for it once.
static LOADING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The consoles whose discs are read, and the list naming their games.
fn list_of(console: &str) -> Option<&'static str> {
    Some(match crate::platforms::canonical(console).unwrap_or(console) {
        "psx" => "Sony - PlayStation",
        "ps2" => "Sony - PlayStation 2",
        "ngc" => "Nintendo - GameCube",
        "wii" => "Nintendo - Wii",
        _ => return None,
    })
}

fn is_playstation(list: &str) -> bool {
    list.starts_with("Sony")
}

/// A PlayStation code at the start of `text`, however it is written (`SLUS-20312`,
/// `SLUS_203.12`, `SLUS20312`), as the lists write it.
fn playstation_code(text: &str) -> Option<String> {
    let letters = text.get(..4).filter(|l| l.bytes().all(|b| b.is_ascii_alphabetic()))?;
    let mut digits = String::new();
    let mut rest = text[4..].chars().peekable();
    rest.next_if(|c| matches!(c, '-' | '_' | ' '));
    for c in rest {
        match c {
            '0'..='9' => digits.push(c),
            '.' if digits.len() == 3 => {}
            _ => break,
        }
    }
    (digits.len() == 5).then(|| format!("{}-{digits}", letters.to_ascii_uppercase()))
}

/// The key a list's serial goes by: `SLUS-20312` of `SLUS-20312/GH`, and the four letters every
/// GameCube and Wii code holds (`GZ2P` of `DL-DOL-GZ2P-EUR`).
fn key_of_serial(serial: &str, playstation: bool) -> Option<String> {
    if playstation {
        return playstation_code(serial.trim());
    }
    serial.trim().split('-').find(|p| p.len() == 4 && p.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())).map(str::to_string)
}

/// The names in a clrmamepro list, by disc code. A game's own `name` and `serial` lines are read;
/// its files' (`rom ( … )`) are not.
fn parse(list: &str, playstation: bool) -> Names {
    let quoted = |line: &str, field: &str| line.strip_prefix(field)?.trim().strip_prefix('"')?.strip_suffix('"').map(str::to_string);
    let mut out = Names::new();
    let mut name: Option<String> = None;
    for line in list.lines().map(str::trim) {
        if line == "game (" {
            name = None;
        } else if let Some(n) = quoted(line, "name ") {
            name = Some(n);
        } else if let Some(serial) = quoted(line, "serial ") {
            let Some(name) = &name else { continue };
            for key in serial.split(',').filter_map(|s| key_of_serial(s, playstation)) {
                let names = out.entry(key).or_default();
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
    }
    // The first release's box before its revisions', and full games before demos.
    let extra = |n: &str| ["(Rev", "(Demo", "(Beta", "(EDC)", "(Alt"].iter().filter(|t| n.contains(**t)).count();
    for names in out.values_mut() {
        names.sort_by(|a, b| (extra(a), a.len(), a).cmp(&(extra(b), b.len(), b)));
        names.truncate(MAX_NAMES);
    }
    out
}

/// The list for a console: from memory, the cache folder or libretro. None when it can't be had.
async fn names(lib: &Library, list: &'static str) -> Option<Arc<Names>> {
    let loaded = || LOADED.locked().as_ref().and_then(|l| l.get(list).cloned());
    if let Some(names) = loaded() {
        return Some(names);
    }
    let _turn = LOADING.lock().await;
    if let Some(names) = loaded() {
        return Some(names);
    }
    let file = lib.disc_names_dir().join(format!("{list}.dat"));
    let fresh = file.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age < LIST_TTL);
    if !fresh {
        // An older copy still serves when the new one can't be fetched.
        if let Err(e) = download(list, &file).await {
            log::debug!("Disc names for {list}: {e}");
        }
    }
    let playstation = is_playstation(list);
    let names = tokio::task::spawn_blocking(move || std::fs::read_to_string(file).ok().map(|t| parse(&t, playstation))).await.ok()??;
    let names = Arc::new(names);
    LOADED.locked().get_or_insert_with(HashMap::new).insert(list, names.clone());
    Some(names)
}

async fn download(list: &str, file: &Path) -> Result<(), String> {
    let url = format!("{LISTS}{}.dat", list.replace(' ', "%20"));
    let mut res = crate::http::client().get(url).send().await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len() + chunk.len() > MAX_LIST {
            return Err("the list is too large".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if !bytes.starts_with(b"clrmamepro") {
        return Err("not a list of games".into());
    }
    let dir = file.parent().ok_or("bad list path")?;
    tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    let part = file.with_extension("part");
    tokio::fs::write(&part, bytes).await.map_err(|e| e.to_string())?;
    tokio::fs::rename(&part, file).await.map_err(|e| e.to_string())
}

/// The code written in a file name, as some dumps are named by it: `SLUS-20312`,
/// `SLUS_203.12.Final Fantasy X`, `GZ2P01`, `Twilight Princess [GZ2P01]`.
fn code_in_name(name: &str, playstation: bool) -> Option<String> {
    let mut words = name.split(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '(' | ')')).filter(|w| !w.is_empty());
    if playstation {
        return words.find_map(playstation_code);
    }
    let bracketed = name.split('[').skip(1).filter_map(|p| p.split(']').next());
    std::iter::once(name).chain(bracketed)
        .find(|id| id.len() == 6 && id.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) && id.bytes().any(|b| b.is_ascii_digit()))
        .map(|id| id[..4].to_string())
}

/// The code on the disc itself. Reads a few sectors, never the whole image.
fn code_on_disc(path: &Path, playstation: bool) -> Option<String> {
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let id = if ext == "chd" {
        chd_code(path)?
    } else {
        crate::recomp::disc_ids(path).ok()?.into_iter().next()?
    };
    if playstation { playstation_code(&id) } else { id.get(..4).filter(|_| id.len() == 6).map(str::to_string) }
}

/// A PlayStation disc's code from a CHD, the compressed format most collections use.
fn chd_code(path: &Path) -> Option<String> {
    let iso = iso9660::ISO9660::new(ChdDisc::open(path)?).ok()?;
    ["SYSTEM.CNF", "SYSTEM.CNF;1"].iter().find_map(|name| {
        let Ok(Some(iso9660::DirectoryEntry::File(file))) = iso.open(name) else { return None };
        let mut bytes = Vec::new();
        file.read().take(65536).read_to_end(&mut bytes).ok()?;
        crate::recomp::playstation_boot_code(&bytes)
    })
}

/// The 2048-byte sectors of a CHD's first track, one compressed block in memory at a time.
struct ChdDisc {
    chd: chd::Chd<std::io::BufReader<std::fs::File>>,
    block: Vec<u8>,
    packed: Vec<u8>,
    held: Option<u32>,
    unit: u64,
    /// Where a sector's data starts in its unit.
    prefix: u64,
    size: u64,
    position: u64,
}

impl ChdDisc {
    fn open(path: &Path) -> Option<Self> {
        let chd = chd::Chd::open(std::io::BufReader::new(std::fs::File::open(path).ok()?), None).ok()?;
        let header = chd.header();
        let (unit, block, bytes) = (u64::from(header.unit_bytes()), header.hunk_size(), header.logical_bytes());
        // A unit is a DVD sector, or a CD sector with its headers and subcode. Blocks are a few
        // units; a huge one isn't a disc.
        if unit < 2048 || block > 16 * 1024 * 1024 || !u64::from(block).is_multiple_of(unit) {
            return None;
        }
        let mut disc = Self { chd, block: vec![0; block as usize], packed: Vec::new(), held: None, unit, prefix: 0, size: bytes / unit * 2048, position: 0 };
        // The volume descriptor is at sector 16; CD sectors may have 16 or 24 bytes before their data.
        let prefixes: &[u64] = if unit == 2048 { &[0] } else { &[0, 16, 24] };
        for prefix in prefixes {
            disc.prefix = *prefix;
            disc.position = 16 * 2048 + 1;
            let mut mark = [0u8; 5];
            if disc.read_exact(&mut mark).is_ok() && &mark == b"CD001" {
                disc.position = 0;
                return Some(disc);
            }
        }
        None
    }
}

impl Read for ChdDisc {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.position >= self.size || out.is_empty() {
            return Ok(0);
        }
        let within = self.position % 2048;
        let at = self.position / 2048 * self.unit + self.prefix + within;
        let block = self.block.len() as u64;
        let wanted = u32::try_from(at / block).map_err(std::io::Error::other)?;
        if self.held != Some(wanted) {
            self.held = None;
            self.chd.hunk(wanted).and_then(|mut h| h.read_hunk_in(&mut self.packed, &mut self.block)).map_err(|e| std::io::Error::other(e.to_string()))?;
            self.held = Some(wanted);
        }
        let start = (at % block) as usize;
        // A sector's data never crosses its unit, nor a unit its block.
        let n = out.len().min((2048 - within) as usize).min(self.block.len() - start);
        out[..n].copy_from_slice(&self.block[start..start + n]);
        self.position += n as u64;
        Ok(n)
    }
}

impl Seek for ChdDisc {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        let next = match from {
            SeekFrom::Start(v) => Some(v),
            SeekFrom::Current(v) => self.position.checked_add_signed(v),
            SeekFrom::End(v) => self.size.checked_add_signed(v),
        };
        self.position = next.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid disc offset"))?;
        Ok(self.position)
    }
}

/// Whether a file name is only a disc code, so no title can be read from it.
pub fn is_only_a_code(console: &str, name: &str) -> bool {
    let Some(list) = list_of(console) else { return false };
    let name = name.trim();
    if is_playstation(list) { name.len() <= 11 && playstation_code(name).is_some() } else { name.len() == 6 && code_in_name(name, false).is_some() }
}

/// The names a game's disc code gives it, best first; empty for other consoles, a code not in the
/// list, or a list that can't be fetched. `path` is the game's file, when it is on this device.
pub async fn of_game(lib: &Library, console: &str, file_names: &[String], path: Option<&Path>) -> Vec<String> {
    let Some(list) = list_of(console) else { return Vec::new() };
    let playstation = is_playstation(list);
    let path: Option<PathBuf> = path.map(Path::to_path_buf);
    let on_disc = tokio::task::spawn_blocking(move || path.filter(|p| p.is_file()).and_then(|p| code_on_disc(&p, playstation))).await.ok().flatten();
    // The disc knows better than the file name.
    let Some(code) = on_disc.or_else(|| file_names.iter().find_map(|n| code_in_name(n, playstation))) else { return Vec::new() };
    names(lib, list).await.and_then(|n| n.get(&code).cloned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PS2: &str = "clrmamepro (\n\tname \"Sony - PlayStation 2\"\n)\n\ngame (\n\tname \"Final Fantasy X (USA) (Rev 1)\"\n\tregion \"USA\"\n\tserial \"SLUS-20312/GH\"\n\trom ( name \"other.iso\" size 1 serial \"SLUS-99999\" )\n)\ngame (\n\tname \"Final Fantasy X (USA)\"\n\tserial \"SLUS-20312\"\n)\ngame (\n\tname \"Two Codes (Europe)\"\n\tserial \"SLES-50001, SLES-50002\"\n)\n";

    #[test]
    fn lists_are_read_by_disc_code_with_first_releases_first() {
        let names = parse(PS2, true);
        assert_eq!(names["SLUS-20312"], ["Final Fantasy X (USA)", "Final Fantasy X (USA) (Rev 1)"]);
        assert_eq!(names["SLES-50002"], ["Two Codes (Europe)"]);
        assert!(!names.contains_key("SLUS-99999"), "a file's own serial is not the game's");
        let gc = parse("game (\n\tname \"Zelda (Europe)\"\n\tserial \"DL-DOL-GZ2P-EUR\"\n)\ngame (\n\tname \"Pyramid (USA)\"\n\tserial \"RVL-SP3E-USA-B0\"\n)\n", false);
        assert_eq!(gc["GZ2P"], ["Zelda (Europe)"]);
        assert_eq!(gc["SP3E"], ["Pyramid (USA)"]);
    }

    #[test]
    fn codes_are_read_from_file_names() {
        for name in ["SLUS-20312", "SLUS_203.12", "slus_203.12.Final Fantasy X", "Final Fantasy X [SLUS-20312]", "SLUS20312"] {
            assert_eq!(code_in_name(name, true).as_deref(), Some("SLUS-20312"), "{name}");
        }
        assert_eq!(code_in_name("Final Fantasy X (USA)", true), None);
        assert_eq!(code_in_name("Area 51", true), None);
        assert_eq!(code_in_name("GZ2P01", false).as_deref(), Some("GZ2P"));
        assert_eq!(code_in_name("Twilight Princess [GZ2P01]", false).as_deref(), Some("GZ2P"));
        assert_eq!(code_in_name("Twilight Princess", false), None);
        assert_eq!(code_in_name("PIKMIN", false), None, "a word is not a code");
        assert!(is_only_a_code("ps2", "SLUS_203.12") && is_only_a_code("ngc", "GZ2P01"));
        assert!(!is_only_a_code("ps2", "SLUS_203.12.Final Fantasy X") && !is_only_a_code("snes", "SLUS-20312"));
    }

    /// An ISO holding only SYSTEM.CNF: descriptor at sector 16, root folder at 18, file at 19.
    fn iso(cnf: &[u8]) -> Vec<u8> {
        let both = |n: u32| [n.to_le_bytes(), n.to_be_bytes()].concat();
        let record = |name: &[u8], sector: u32, size: u32, flags: u8| {
            let len = 33 + name.len() + (name.len() + 1) % 2;
            let mut r = vec![len as u8, 0];
            r.extend(both(sector));
            r.extend(both(size));
            r.extend([100, 1, 1, 0, 0, 0, 0, flags, 0, 0, 1, 0, 0, 1, name.len() as u8]);
            r.extend(name);
            r.resize(len, 0);
            r
        };
        let mut out = vec![0u8; 20 * 2048];
        let root = record(&[0], 18, 2048, 2);
        let d = &mut out[16 * 2048..17 * 2048];
        d[0] = 1;
        d[1..6].copy_from_slice(b"CD001");
        d[6] = 1;
        d[8..72].fill(b' ');
        d[80..88].copy_from_slice(&both(20));
        d[120..124].copy_from_slice(&[1, 0, 0, 1]);
        d[124..128].copy_from_slice(&[1, 0, 0, 1]);
        d[128..132].copy_from_slice(&[0, 8, 8, 0]);
        d[156..156 + root.len()].copy_from_slice(&root);
        d[190..813].fill(b' ');
        for date in [813, 830, 847, 864] {
            d[date..date + 16].fill(b'0');
        }
        d[881] = 1;
        let e = &mut out[17 * 2048..18 * 2048];
        e[0] = 255;
        e[1..6].copy_from_slice(b"CD001");
        e[6] = 1;
        let files = [root, record(&[1], 18, 2048, 2), record(b"SYSTEM.CNF;1", 19, cnf.len() as u32, 0)].concat();
        out[18 * 2048..18 * 2048 + files.len()].copy_from_slice(&files);
        out[19 * 2048..19 * 2048 + cnf.len()].copy_from_slice(cnf);
        out
    }

    /// An uncompressed version 5 CHD of `units`, each `unit` bytes, eight to a block.
    fn chd_of(units: &[u8], unit: u32) -> Vec<u8> {
        let block = unit * 8;
        let blocks = (units.len() as u32).div_ceil(block);
        let mut out = b"MComprHD".to_vec();
        out.extend(124u32.to_be_bytes());
        out.extend(5u32.to_be_bytes());
        out.extend([0u8; 16]); // no compression
        out.extend((units.len() as u64).to_be_bytes());
        out.extend(124u64.to_be_bytes()); // the block map follows the header
        out.extend(0u64.to_be_bytes());
        out.extend(block.to_be_bytes());
        out.extend(unit.to_be_bytes());
        out.resize(124, 0);
        for i in 0..blocks {
            out.extend((i + 1).to_be_bytes());
        }
        assert!(out.len() <= block as usize);
        out.resize(block as usize, 0);
        out.extend(units);
        out.resize((block * (blocks + 1)) as usize, 0);
        out
    }

    #[test]
    fn codes_are_read_from_discs_plain_and_in_a_chd() {
        let dir = std::env::temp_dir().join(format!("romora-disc-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image = iso(b"BOOT2 = cdrom0:\\SLUS_203.12;1\r\nVER = 1.00\r\n");
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let code = |p: &Path| code_on_disc(p, true);
        assert_eq!(code(&write("dvd.iso", &image)).as_deref(), Some("SLUS-20312"));
        assert_eq!(code(&write("dvd.chd", &chd_of(&image, 2048))).as_deref(), Some("SLUS-20312"));
        // A CD in a CHD: each sector has 24 bytes before its data, and subcode after.
        let cd: Vec<u8> = image.chunks(2048).flat_map(|s| { let mut u = vec![0; 24]; u.extend(s); u.resize(2448, 0); u }).collect();
        assert_eq!(code(&write("cd.chd", &chd_of(&cd, 2448))).as_deref(), Some("SLUS-20312"));
        assert_eq!(code(&write("broken.chd", b"MComprHD nonsense")), None);
        assert_eq!(code(&write("notes.iso", b"not a disc")), None);
        let mut gc = vec![0u8; 0x100];
        gc[..6].copy_from_slice(b"GZ2P01");
        gc[0x1c..0x20].copy_from_slice(b"\xc2\x33\x9f\x3d");
        assert_eq!(code_on_disc(&write("tp.iso", &gc), false).as_deref(), Some("GZ2P"));
        std::fs::remove_dir_all(dir).ok();
    }

    /// Needs the network: `cargo test live_disc_names -- --ignored`.
    #[test]
    #[ignore]
    fn live_disc_names() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = std::env::temp_dir().join(format!("romora-disc-lists-{}", std::process::id()));
        for (console, code, name) in [("psx", "SCUS-94163", "Final Fantasy VII (USA"), ("ps2", "SLUS-20312", "Final Fantasy X (USA"), ("ngc", "GALE", "Super Smash Bros. Melee (USA"), ("wii", "RMGE", "Super Mario Galaxy (USA")] {
            let list = list_of(console).unwrap();
            let file = dir.join(format!("{console}.dat"));
            rt.block_on(download(list, &file)).unwrap();
            let names = parse(&std::fs::read_to_string(&file).unwrap(), is_playstation(list));
            println!("{list}: {} codes, {code} = {:?}", names.len(), names.get(code));
            assert!(names[code].iter().any(|n| n.starts_with(name)), "{:?}", names[code]);
        }
        std::fs::remove_dir_all(dir).ok();
    }
}
