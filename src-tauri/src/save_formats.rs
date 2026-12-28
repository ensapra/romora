//! Which save file each emulator writes per console, whether a game's current save carries
//! over to another way to play, and the copy that lets one save move between emulators that
//! keep it the same way under different file names (mGBA `.sav` and RetroArch `.srm`).
//!
//! The data is each emulator entry's `save_formats` (the Romora Addon, or any Addon that gives it). Emulators without
//! it are "unknown": Romora never guesses that a save carries over.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

use serde::Serialize;
use tauri::State;

use crate::catalog::{Kind, Manifest, SaveFormat};
use crate::library::Library;
use crate::platforms;
use crate::save_files::ARCHIVE as PORT_ARCHIVE;
use crate::text::id_file_name;

/// The save file an emulator writes for this console, when its entry says.
pub fn of<'a>(m: &'a Manifest, system: &str) -> Option<&'a SaveFormat> {
    if m.kind != Kind::Emulator {
        return None;
    }
    m.save_formats.iter().find(|f| f.systems.iter().any(|s| platforms::same(s, system)))
}

/// How a save file with this extension is laid out on this console, when every emulator that
/// writes that extension agrees.
pub fn format_of_ext(catalog: &[Manifest], system: &str, ext: &str) -> Option<String> {
    let mut found = catalog.iter().filter_map(|m| of(m, system)).filter(|f| f.ext.eq_ignore_ascii_case(ext)).map(|f| f.format.as_str());
    let first = found.next()?;
    found.all(|f| f == first).then(|| first.to_string())
}

// ---------- Converters ----------
//
// Only layouts read from the emulators' own source code. BizHawk's GBA core (mGBA) keeps the
// save in a 128 KiB buffer filled with 0xFF, with mGBA's own save file (data, then its 16-byte
// clock when the game has one) at the start: TASEmulators/mgba `bizinterface.c` (`sram`,
// `BizGetSaveRam`) and BizHawk `MGBAHawk.ISaveRam.cs`.

const BIZHAWK_GBA_SIZE: usize = 0x20000;
const GBA_RTC_SIZE: usize = 16;

/// Whether Romora can turn a save of layout `from` into `to` on this console.
pub fn convertible(system: &str, from: &str, to: &str) -> bool {
    platforms::same(system, "gba") && matches!((from, to), ("raw", "bizhawk-gba") | ("bizhawk-gba", "raw"))
}

/// The save in layout `to`, or None when it can't be converted. `rom` tells the save's real
/// size where the layout doesn't.
pub fn convert(system: &str, from: &str, to: &str, mut bytes: Vec<u8>, rom: &Path) -> Option<Vec<u8>> {
    if from == to {
        return Some(bytes);
    }
    if !convertible(system, from, to) {
        return None;
    }
    match to {
        "bizhawk-gba" => {
            if bytes.len() < BIZHAWK_GBA_SIZE {
                bytes.resize(BIZHAWK_GBA_SIZE, 0xff);
            }
            Some(bytes)
        }
        _ => {
            // Cut BizHawk's buffer to the cartridge's save size, keeping a clock if one follows.
            let size = gba_save_size(&std::fs::read(rom).ok()?)?;
            let clock = bytes.get(size..size + GBA_RTC_SIZE).filter(|c| c.iter().any(|b| *b != 0xff)).is_some();
            bytes.truncate(if clock { size + GBA_RTC_SIZE } else { size });
            (bytes.len() >= size).then_some(bytes)
        }
    }
}

/// A GBA game's save size, from the save library id Nintendo's SDK puts in every ROM.
fn gba_save_size(rom: &[u8]) -> Option<usize> {
    let has = |id: &[u8]| rom.windows(id.len()).any(|w| w == id);
    if has(b"FLASH1M_V") {
        Some(0x20000)
    } else if has(b"FLASH512_V") || has(b"FLASH_V") {
        Some(0x10000)
    } else if has(b"SRAM_V") || has(b"SRAM_F_V") {
        Some(0x8000)
    } else if has(b"EEPROM_V") {
        // 512 B or 8 KiB; the ROM doesn't say. Emulators read a larger file fine.
        Some(0x2000)
    } else {
        None
    }
}

/// The archive of a port whose setup profile says where its saves are.
#[cfg(not(target_os = "android"))]
pub fn port_archive(id: &str) -> String {
    format!("{}{PORT_ARCHIVE}", id_file_name(id))
}

/// Whether the game's current save works with a way to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Compat {
    /// Same file, or the same layout under another name (Romora copies it over at start).
    Works,
    /// Another layout Romora converts at start (asked first, unless Settings says what to do).
    Converts,
    /// It keeps saves its own way: the game starts without the current save, which stays put.
    New,
    /// Its save layout isn't known.
    Unknown,
}

/// Can `m` use the save in `file` (a file name in the game's save folder)?
pub fn compat(catalog: &[Manifest], m: &Manifest, system: &str, file: &str) -> Compat {
    if let Some(port) = file.strip_suffix(PORT_ARCHIVE) {
        let works = m.kind == Kind::Port && id_file_name(&m.id) == port || m.saves.iter().filter_map(crate::launcher::archive_name).any(|name| name == file);
        return if works { Compat::Works } else { Compat::New };
    }
    if m.kind == Kind::Port {
        // A console's save file is no port's. Of anything else only the contents can tell.
        let known = file.rsplit_once('.').is_some_and(|(_, ext)| format_of_ext(catalog, system, ext).is_some() || crate::launcher::is_save_extension(&ext.to_lowercase()));
        return if known { Compat::New } else { Compat::Unknown };
    }
    let Some(target) = of(m, system) else { return Compat::Unknown };
    let Some((_, ext)) = file.rsplit_once('.') else { return Compat::Unknown };
    if ext.eq_ignore_ascii_case(&target.ext) {
        return Compat::Works;
    }
    match format_of_ext(catalog, system, ext) {
        Some(f) if f == target.format => Compat::Works,
        Some(f) if convertible(system, &f, &target.format) => Compat::Converts,
        Some(_) => Compat::New,
        None => Compat::Unknown,
    }
}

/// Whether `m` can use a save file with this extension: its own type, the same layout under
/// another one, or a layout Romora converts.
pub fn reads(catalog: &[Manifest], m: &Manifest, system: &str, ext: &str) -> bool {
    let Some(target) = of(m, system) else { return false };
    ext.eq_ignore_ascii_case(&target.ext) || format_of_ext(catalog, system, ext).is_some_and(|f| f == target.format || convertible(system, &f, &target.format))
}

/// [`compat`], by what the file at `path` holds where its name can't tell.
fn compat_of(catalog: &[Manifest], m: &Manifest, game: &crate::library::GameFile, path: &Path) -> Compat {
    use crate::save_match::{self, Fits};
    let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let system = &game.platform;
    let by_name = compat(catalog, m, system, &file);
    if by_name == Compat::Works || by_name == Compat::Converts || !path.is_file() {
        return by_name;
    }
    let zip = crate::save_files::is_zip(path);
    let own = crate::launcher::save_location(&m.saves, crate::catalog::current_platform(), system);
    let archive = own.and_then(crate::launcher::archive_name).or_else(|| (m.kind == Kind::Port).then(|| format!("{}{PORT_ARCHIVE}", id_file_name(&m.id))));
    let Some(archive) = archive else {
        // One save in a ZIP, for an emulator that reads one file.
        let fits = zip && !file.ends_with(PORT_ARCHIVE) && crate::saves::holds_save_for(path, &game.path, &|ext| reads(catalog, m, system, ext));
        return if fits { Compat::Works } else { by_name };
    };
    let wants = save_match::wants(catalog, m, crate::catalog::current_platform(), &save_match::game_of(game));
    if !zip && by_name == Compat::New {
        return by_name;
    }
    if file.ends_with(PORT_ARCHIVE) && wants.is_none() {
        return Compat::New;
    }
    let archive = path.with_file_name(archive);
    match save_match::fits(path, Some(&archive).filter(|a| a.exists()).map(|a| a.as_path()), wants.as_ref(), &save_match::declared(m, own.map(|l| l.path.as_str()))) {
        Fits::Yes => Compat::Works,
        Fits::Unsure => Compat::Unknown,
        Fits::No => Compat::New,
    }
}

/// Who a save file belongs to, for the name players see. `played`: how the game is played now;
/// it wins when several programs keep the file the same way. None: any of several could have
/// written it.
pub fn program<'a>(catalog: &'a [Manifest], played: Option<&'a Manifest>, system: &str, file: &str) -> Option<&'a Manifest> {
    let ext = file.rsplit_once('.').map(|(_, ext)| ext).unwrap_or_default();
    let writes = |m: &Manifest| {
        if file.ends_with(PORT_ARCHIVE) {
            compat(catalog, m, system, file) == Compat::Works
        } else if let Some((id, _)) = file.strip_suffix(".handoff.zip").map(|f| f.split_once('.').unwrap_or((f, ""))) {
            id_file_name(&m.id) == id
        } else {
            of(m, system).is_some_and(|f| f.ext.eq_ignore_ascii_case(ext))
        }
    };
    if let Some(m) = played.filter(|m| writes(m)) {
        return Some(m);
    }
    let mut found = catalog.iter().filter(|m| writes(m));
    match (found.next(), found.next()) {
        (Some(only), None) => Some(only),
        // A raw file only the port has a use for, or one nothing in the catalog describes.
        _ => played.filter(|m| !file.ends_with(".zip") && (m.kind == Kind::Port || of(m, system).is_none())),
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}

/// What to do when the game's save is another emulator's and has to be converted (not just
/// renamed) for the one starting. Chosen by the player when asked, or in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveChoice {
    /// Ask before the game starts.
    #[default]
    Ask,
    /// Don't convert: the game starts without it; the old save stays as it is.
    NewSave,
    /// Convert it; the new copy becomes the save in use and the old one goes to the backups.
    Replace,
    /// Convert it, and keep the old one as its own save that keeps syncing.
    Keep,
}

/// A save Romora would copy or convert for an emulator before it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    /// The save it starts from, in the game's save folder.
    pub from_file: String,
    /// The file the emulator reads.
    pub to_file: String,
    /// True when the layout changes (asked about); false for a rename.
    pub converts: bool,
    /// The emulator starting.
    pub emulator: String,
    #[serde(skip)]
    source: std::path::PathBuf,
    #[serde(skip)]
    from_format: String,
}

/// The save to bring over for `m`, if any: the game's newest save in another emulator's file
/// with the same layout or one Romora converts, when it is newer than `m`'s own file.
pub fn plan(catalog: &[Manifest], m: &Manifest, system: &str, save_dir: &Path, rom: &Path) -> Option<Plan> {
    let target = of(m, system)?;
    let stem = rom.file_stem()?.to_string_lossy().to_lowercase();
    let kept = kept(save_dir);
    let (when, source, from_format) = std::fs::read_dir(save_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            let (s, ext) = name.rsplit_once('.')?;
            let format = format_of_ext(catalog, system, ext)?;
            let usable = !name.starts_with('.')
                && !kept.contains(&name)
                && s.to_lowercase() == stem
                && !ext.eq_ignore_ascii_case(&target.ext)
                && (format == target.format || convertible(system, &format, &target.format));
            usable.then(|| Some((modified(&p)?, p, format)))?
        })
        .max_by_key(|(t, _, _)| *t)?;
    let to_file = format!("{}.{}", source.file_stem()?.to_string_lossy(), target.ext);
    if modified(&save_dir.join(&to_file)).is_some_and(|t| t >= when) {
        return None;
    }
    Some(Plan {
        from_file: source.file_name()?.to_string_lossy().into_owned(),
        to_file,
        converts: from_format != target.format,
        emulator: m.name.clone(),
        source,
        from_format,
    })
}

/// Before an emulator starts: when the game's newest save is another emulator's file with the
/// same layout, copy it to the name this emulator reads; when it needs converting, do what
/// `choice` says (Ask counts as Keep: nothing is lost). An older file in the way is kept as
/// `<name>.<time>.bak`. Returns a note for the player.
pub fn adopt(catalog: &[Manifest], m: &Manifest, system: &str, save_dir: &Path, rom: &Path, choice: SaveChoice) -> Result<Option<String>, String> {
    let Some(target) = of(m, system) else { return Ok(None) };
    if crate::launcher::names_saves_after_game(m, system) && crate::saves::name_for_emulator(save_dir, rom, &target.ext, &|ext| reads(catalog, m, system, ext))? {
        log::info!("saves: named a save in {} after its game", save_dir.display());
    }
    let Some(plan) = plan(catalog, m, system, save_dir, rom) else { return Ok(None) };
    if plan.converts && choice == SaveChoice::NewSave {
        return Ok(Some(format!("{} starts a new save. Your {} save stays as it is.", m.name, plan.from_file)));
    }
    let dest = save_dir.join(&plan.to_file);
    let bytes = std::fs::read(&plan.source).map_err(|e| format!("Could not read your save for {}: {e}", m.name))?;
    let Some(bytes) = convert(system, &plan.from_format, &target.format, bytes, rom) else { return Ok(None) };
    if dest.exists() {
        let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let aside = save_dir.join(format!("{}.{secs}.bak", plan.to_file));
        std::fs::rename(&dest, &aside).map_err(|e| format!("Could not keep the old {}: {e}", plan.to_file))?;
    }
    let tmp = save_dir.join(format!(".{}.romora-tmp", plan.to_file));
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Could not copy your save for {}: {e}", m.name))?;
    std::fs::rename(&tmp, &dest).map_err(|e| format!("Could not copy your save for {}: {e}", m.name))?;
    // Newest now, so sync keeps this copy as the game's save in use.
    let _ = std::fs::File::options().write(true).open(&dest).and_then(|f| f.set_modified(SystemTime::now()));
    if plan.converts && choice != SaveChoice::Replace {
        keep(save_dir, &plan.from_file)?;
        return Ok(Some(format!("Your save ({}) was converted to {} for {}. The original stays as its own save.", plan.from_file, plan.to_file, m.name)));
    }
    let how = if plan.converts { "converted" } else { "copied" };
    Ok(Some(format!("Your save ({}) was {how} to {} for {}.", plan.from_file, plan.to_file, m.name)))
}

const KEEP_FILE: &str = ".romora-keep.json";

/// Saves the player chose to keep as their own save next to a converted copy: sync keeps
/// syncing them instead of setting them aside. Kept in the game's save folder (hidden, never
/// synced).
pub fn kept(save_dir: &Path) -> std::collections::BTreeSet<String> {
    std::fs::read_to_string(save_dir.join(KEEP_FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn keep(save_dir: &Path, file: &str) -> Result<(), String> {
    let mut list = kept(save_dir);
    list.insert(file.to_string());
    let text = serde_json::to_string(&list).map_err(|e| e.to_string())?;
    std::fs::write(save_dir.join(KEEP_FILE), text).map_err(|e| format!("Could not note the kept save: {e}"))
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveCompat {
    /// The game's current save file, if it has one.
    pub file: Option<String>,
    /// By way-to-play id.
    pub options: BTreeMap<String, Compat>,
}

/// Whether the game's current save (on this device, else on RomM) works with each way to play.
#[tauri::command]
pub async fn save_compat(lib: State<'_, Library>, id: String, options: Vec<String>) -> Result<SaveCompat, String> {
    let game = lib.game_file(&id).await?;
    let Some(file) = crate::saves::latest_save(&lib, &id, &game.save_dir).await else {
        return Ok(SaveCompat { file: None, options: BTreeMap::new() });
    };
    let catalog = crate::catalog::all();
    let options = options
        .into_iter()
        .filter_map(|o| {
            let m = catalog.iter().find(|m| m.id == o)?;
            Some((o, compat_of(&catalog, m, &game, &game.save_dir.join(&file))))
        })
        .collect();
    Ok(SaveCompat { file: Some(file), options })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::entry;
    use serde_json::json;

    fn catalog() -> Vec<Manifest> {
        let build = json!([{ "platform": "windows-x86_64", "asset": "\\.zip$" }]);
        let emu = |id: &str, ext: &str, format: &str| {
            entry(json!({ "id": id, "name": id, "kind": "emulator", "systems": ["gba"], "source": { "repo": format!("a/{id}") }, "builds": build,
                "save_formats": [{ "systems": ["gba"], "ext": ext, "format": format }] }))
        };
        vec![
            emu("mgba", "sav", "raw"),
            emu("retroarch", "srm", "raw"),
            emu("bizhawk", "SaveRAM", "bizhawk-gba"),
            entry(json!({ "id": "other", "name": "Other", "kind": "emulator", "systems": ["gba"], "source": { "repo": "a/other" }, "builds": build })),
            entry(json!({ "id": "port", "name": "Port", "kind": "port", "source": { "repo": "a/port" }, "builds": build,
                "games": [{ "platform": "gba", "title": "Game" }] })),
        ]
    }

    fn by(cat: &[Manifest], id: &str) -> Manifest {
        cat.iter().find(|m| m.source_id == id).unwrap().clone()
    }

    #[test]
    fn tells_which_ways_to_play_can_use_a_save() {
        let cat = catalog();
        let c = |id: &str, file: &str| compat(&cat, &by(&cat, id), "gba", file);
        assert_eq!(c("mgba", "Game.sav"), Compat::Works);
        assert_eq!(c("retroarch", "Game.sav"), Compat::Works, "same layout, other name");
        assert_eq!(c("bizhawk", "Game.sav"), Compat::Converts);
        assert_eq!(c("mgba", "Game.SaveRAM"), Compat::Converts);
        assert_eq!(c("bizhawk", "Game.saveram"), Compat::Works);
        assert_eq!(c("other", "Game.sav"), Compat::Unknown);
        assert_eq!(c("mgba", "Game.xyz"), Compat::Unknown);
        assert_eq!(c("port", "Game.sav"), Compat::New);
        let port = by(&cat, "port");
        let archive = format!("{}{PORT_ARCHIVE}", id_file_name(&port.id));
        assert_eq!(c("port", &archive), Compat::Works);
        assert_eq!(c("mgba", &archive), Compat::New);
    }

    #[test]
    fn tells_which_program_a_save_belongs_to() {
        let cat = catalog();
        let who = |played: &str, file: &str| program(&cat, cat.iter().find(|m| m.source_id == played), "gba", file).map(|m| m.source_id.clone());
        let port = by(&cat, "port").id;
        assert_eq!(who("bizhawk", "Game.SaveRAM").as_deref(), Some("bizhawk"));
        assert_eq!(who("retroarch", "Game.SaveRAM").as_deref(), Some("bizhawk"), "only BizHawk writes it");
        assert_eq!(who("bizhawk", &port_archive(&port)).as_deref(), Some("port"));
        assert_eq!(who("port", "01-GZ2E-gczelda2.gci").as_deref(), Some("port"), "a raw file for the port");
        assert_eq!(who("bizhawk", "Game.xyz"), None);
        assert_eq!(who("bizhawk", "gone.romora-saves.zip"), None);
        assert_eq!(who("bizhawk", &format!("{port}.linux.handoff.zip")).as_deref(), Some("port"));
    }

    #[test]
    fn copies_a_save_with_the_same_layout_for_the_next_emulator() {
        let cat = catalog();
        let dir = std::env::temp_dir().join(format!("romora-save-formats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rom = Path::new("/games/gba/Game.gba");
        std::fs::write(dir.join("Game.sav"), b"progress").unwrap();
        std::fs::write(dir.join("Game.SaveRAM"), b"bizhawk").unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(dir.join("Game.SaveRAM")).unwrap().set_modified(old).unwrap();

        let note = adopt(&cat, &by(&cat, "retroarch"), "gba", &dir, rom, SaveChoice::Replace).unwrap();
        assert!(note.is_some());
        assert_eq!(std::fs::read(dir.join("Game.srm")).unwrap(), b"progress");
        assert!(dir.join("Game.sav").is_file(), "the original stays");
        // Already in place: nothing more to do.
        assert_eq!(adopt(&cat, &by(&cat, "retroarch"), "gba", &dir, rom, SaveChoice::Replace).unwrap(), None);
        // BizHawk gets it converted to its own layout.
        let rom_file = dir.join("Game.gba");
        std::fs::write(&rom_file, b"....SRAM_V113....").unwrap();
        let p = plan(&cat, &by(&cat, "bizhawk"), "gba", &dir, &rom_file).unwrap();
        assert!(p.converts && p.to_file == "Game.SaveRAM");
        // A new save: nothing converted, nothing touched.
        assert!(adopt(&cat, &by(&cat, "bizhawk"), "gba", &dir, &rom_file, SaveChoice::NewSave).unwrap().is_some());
        assert_eq!(std::fs::read(dir.join("Game.SaveRAM")).unwrap(), b"bizhawk");
        assert!(adopt(&cat, &by(&cat, "bizhawk"), "gba", &dir, &rom_file, SaveChoice::Keep).unwrap().is_some());
        assert!(kept(&dir).contains(&p.from_file), "the original is kept as its own save");
        let biz = std::fs::read(dir.join("Game.SaveRAM")).unwrap();
        assert_eq!(biz.len(), 0x20000);
        assert_eq!(&biz[..8], b"progress");
        assert!(biz[8..].iter().all(|b| *b == 0xff));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn bizhawk_gba_saves_convert_both_ways() {
        let dir = std::env::temp_dir().join(format!("romora-gba-convert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rom = dir.join("Game.gba");
        std::fs::write(&rom, b"xxFLASH512_V131xx").unwrap();
        let raw: Vec<u8> = (0..0x10000u32).map(|i| (i % 251) as u8).collect();

        let biz = convert("gba", "raw", "bizhawk-gba", raw.clone(), &rom).unwrap();
        assert_eq!(biz.len(), 0x20000);
        assert_eq!(convert("gba", "bizhawk-gba", "raw", biz.clone(), &rom).unwrap(), raw, "round trip");

        // A clock after the save comes along.
        let mut with_clock = biz;
        with_clock[0x10000..0x10010].copy_from_slice(&[1; 16]);
        assert_eq!(convert("gba", "bizhawk-gba", "raw", with_clock, &rom).unwrap().len(), 0x10010);

        // Without a known save type there is no safe size: nothing is converted.
        std::fs::write(&rom, b"no ids here").unwrap();
        assert_eq!(convert("gba", "bizhawk-gba", "raw", vec![0; 0x20000], &rom), None);
        assert_eq!(convert("snes", "bizhawk-gba", "raw", vec![0; 4], &rom), None);
        assert_eq!(gba_save_size(b"..FLASH1M_V103.."), Some(0x20000));
        assert_eq!(gba_save_size(b"..EEPROM_V124.."), Some(0x2000));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_label_goes_by_what_a_save_holds() {
        let catalog: Vec<Manifest> = serde_json::from_str(include_str!("../../addons/romora/entries.json")).unwrap();
        let of = |id: &str| catalog.iter().find(|m| m.id == id).unwrap();
        let dir = std::env::temp_dir().join(format!("romora-label-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let game = crate::library::GameFile {
            id: "romm:1".into(), title: "The Legend of Zelda: Ocarina of Time".into(), platform: "switch-2".into(), sha1: None,
            path: "/roms/oot.nsp".into(), downloaded: true, save_dir: dir.clone(), ra_id: None, igdb: None,
        };
        let put = |name: &str, inside: &str| {
            std::fs::write(dir.join(name), crate::save_files::wrap(&[(inside, b"x")])).unwrap();
            dir.join(name)
        };
        // The file this began with: its name is no archive's, and it works.
        let own = put("5a3c9e1f0b7d24680000000000000001.zip", "5a3c9e1f0b7d24680000000000000001/slot_00/progress.sav");
        let emulators = put("switch-saves.romora-saves.zip", "0400486024DEC000/slot_00/progress.sav");
        // Where the catalog knows an emulator's save folder (not on a Mac).
        let reached = |id: &&str| *id == "longshot" || crate::launcher::save_location(&of(id).saves, crate::catalog::current_platform(), "switch-2").is_some();
        for id in ["longshot", "eglantine", "lichii"].into_iter().filter(reached) {
            assert_eq!(compat_of(&catalog, of(id), &game, &own), Compat::Works, "{id}");
            assert_eq!(compat_of(&catalog, of(id), &game, &emulators), Compat::Works, "{id}");
        }
        assert_eq!(compat_of(&catalog, of("longshot"), &game, &put("pictures.zip", "a/b.jpg")), Compat::New);
        // Only on RomM so far: nobody has looked inside.
        assert_eq!(compat_of(&catalog, of("longshot"), &game, &dir.join("elsewhere.zip")), Compat::Unknown);
        std::fs::remove_dir_all(dir).ok();
    }
}
