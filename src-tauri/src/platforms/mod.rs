//! Console names. Romora uses RomM's platform slugs everywhere (`snes`, `psx`, `genesis`), so
//! a folder named like a RomM library, an older RomM server, a catalog entry and a
//! Batocera/ES-DE style folder all land on the same console.
//!
//! The tables come from RomM itself (`scripts/sync-platforms.mjs` regenerates them).

mod romm_data;

use std::collections::HashMap;
use std::sync::OnceLock;

/// Short names our catalog and other front ends use that RomM's lists don't cover.
const EXTRA_ALIASES: &[(&str, &str)] = &[
    ("pce", "tg16"),
    ("pc-engine", "tg16"),
    ("ws", "wonderswan"),
    ("wsc", "wonderswan-color"),
    ("md", "genesis"),
    ("mega-drive", "genesis"),
    ("super-nintendo", "snes"),
    ("super-famicom", "sfam"),
    ("gameboy", "gb"),
    ("gameboy-color", "gbc"),
    ("gameboy-advance", "gba"),
    ("nintendo-ds", "nds"),
    ("nintendo-3ds", "3ds"),
    ("playstation-1", "psx"),
    ("psone", "psx"),
    ("ps1", "psx"),
    ("playstation-2", "ps2"),
    ("playstation-3", "ps3"),
    ("playstation-portable", "psp"),
    ("vita", "psvita"),
    ("master-system", "sms"),
    ("game-gear", "gamegear"),
    ("gg", "gamegear"),
    ("saturn", "saturn"),
    ("32x", "sega32"),
    ("mame", "arcade"),
    // Console ids Addon sources use.
    ("gc", "ngc"),
    ("gcn", "ngc"),
    ("x360", "xbox360"),
    ("og-xbox", "xbox"),
    ("xone", "xboxone"),
    ("xseries", "series-x-s"),
    ("xsx", "series-x-s"),
    ("ds", "nds"),
    ("s32x", "sega32"),
    ("gen", "genesis"),
    ("vb", "virtualboy"),
    ("ami", "amiga"),
];

/// Lowercase letters and digits only, so "Super_Nintendo", "super nintendo" and
/// "SuperNintendo" all compare equal.
fn squash(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn lookup() -> &'static HashMap<String, &'static str> {
    static MAP: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = HashMap::new();
        // Later sources never replace earlier ones: real slugs win over aliases, aliases over
        // display names, so an ambiguous name keeps its most specific meaning.
        for (slug, _) in romm_data::PLATFORMS {
            map.insert(slug.to_string(), *slug);
        }
        for (alias, slug) in romm_data::ALIASES.iter().chain(EXTRA_ALIASES) {
            map.entry(alias.to_string()).or_insert(*slug);
        }
        let squashed: Vec<(String, &'static str)> = romm_data::PLATFORMS
            .iter()
            .map(|(s, _)| (squash(s), *s))
            .chain(romm_data::ALIASES.iter().chain(EXTRA_ALIASES).map(|(a, s)| (squash(a), *s)))
            .chain(romm_data::PLATFORMS.iter().map(|(s, n)| (squash(n), *s)))
            .collect();
        for (key, slug) in squashed {
            map.entry(key).or_insert(slug);
        }
        map
    })
}

/// The RomM slug for a folder name, slug (old or new) or console name, if it is a known one.
pub fn canonical(name: &str) -> Option<&'static str> {
    let lower = name.trim().to_lowercase();
    let map = lookup();
    map.get(&lower)
        .or_else(|| map.get(&lower.replace([' ', '_'], "-")))
        .or_else(|| map.get(&squash(&lower)))
        .copied()
}

/// The slug a folder stands for: the known one, or the folder name itself (lowercased) so
/// unknown consoles still group together.
pub fn slug_for_folder(name: &str) -> String {
    canonical(name).map(str::to_string).unwrap_or_else(|| name.trim().to_lowercase())
}

/// Words that are console names but far more often part of a folder's ordinary name, so
/// they only count when they are the whole folder name.
const COMMON_WORDS: &[&str] = &[
    "doom", "bubble", "luna", "zodiac", "hugo", "triton", "kindle", "flash", "palm", "tutor", "atom", "apple",
    "brew", "plato", "dice", "pebble", "jolt", "newton", "nimrod", "tim", "zinc", "pico", "atmos", "pippin",
    "coco", "adam", "mobile", "type", "vis", "beena", "mugen", "steam", "windows", "win", "mac", "linux", "dos",
    "pc", "zod", "exen", "glulx", "doja", "tads", "gloud", "roku", "stadia", "thomson", "orao",
];

/// The console a folder name stands for, and whether the whole name is that console.
/// Besides exact names it finds a console inside a longer name: `romm_gba`, `GBA ROMs`,
/// `Game Boy Advance (USA)`, trying the longest run of words first.
pub fn console_in_name(name: &str) -> Option<(&'static str, bool)> {
    if let Some(slug) = canonical(name) {
        return Some((slug, true));
    }
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    for len in (1..words.len()).rev() {
        for window in words.windows(len) {
            if len == 1 && (COMMON_WORDS.contains(&window[0].as_str()) || window[0].chars().all(|c| c.is_ascii_digit())) {
                continue;
            }
            if let Some(slug) = canonical(&window.join(" ")) {
                return Some((slug, false));
            }
        }
    }
    None
}

/// The console a ROM's file type belongs to, when only one console uses it. Disc images
/// (`iso`, `chd`, `cue`...) and archives are shared by many consoles, so they give none.
pub fn for_extension(ext: &str) -> Option<&'static str> {
    Some(match ext.to_ascii_lowercase().as_str() {
        "nes" | "unf" | "unif" => "nes",
        "fds" => "fds",
        "sfc" | "smc" => "snes",
        "gb" => "gb",
        "gbc" => "gbc",
        "gba" => "gba",
        "nds" => "nds",
        "3ds" | "cia" => "3ds",
        "n64" | "z64" | "v64" => "n64",
        "nsp" | "xci" => "switch",
        "wbfs" => "wii",
        "vpk" => "psvita",
        "gdi" => "dc",
        "md" | "gen" | "smd" => "genesis",
        "32x" => "sega32",
        "sms" => "sms",
        "gg" => "gamegear",
        "pce" => "tg16",
        "ngp" => "neo-geo-pocket",
        "ngc" => "neo-geo-pocket-color",
        "ws" => "wonderswan",
        "wsc" => "wonderswan-color",
        "lnx" => "lynx",
        "vb" => "virtualboy",
        "a26" => "atari2600",
        "a52" => "atari5200",
        "a78" => "atari7800",
        "col" => "colecovision",
        "vec" => "vectrex",
        "min" => "pokemon-mini",
        "d64" => "c64",
        "adf" => "amiga",
        _ => return None,
    })
}

/// Whether two names mean the same console.
pub fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || matches!((canonical(a), canonical(b)), (Some(x), Some(y)) if x == y)
}

/// A console's display name ("Super Nintendo Entertainment System"), or the name given.
pub fn display_name(name: &str) -> String {
    canonical(name)
        .and_then(|slug| romm_data::PLATFORMS.iter().find(|(s, _)| *s == slug))
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| name.to_string())
}

/// Every console RomM knows, as (slug, display name), for the UI's console names.
pub fn all_names() -> &'static [(&'static str, &'static str)] {
    romm_data::PLATFORMS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_consoles_inside_longer_folder_names() {
        assert_eq!(console_in_name("gba"), Some(("gba", true)));
        assert_eq!(console_in_name("romm_gba"), Some(("gba", false)));
        assert_eq!(console_in_name("GBA ROMs"), Some(("gba", false)));
        assert_eq!(console_in_name("Game Boy Advance (USA)"), Some(("gba", false)));
        assert_eq!(console_in_name("Nintendo 64 games"), Some(("n64", false)));
        assert_eq!(console_in_name("ps2-collection"), Some(("ps2", false)));
        for plain in ["Zelda games", "Hacks", "RPGs", "Doom mods", "Final Fantasy VII", "Disc 1", "Japan", "Favourites", "roms_extra", "Pokemon", "Mario", "Sonic", "Translations", "Homebrew", "New folder", "Zelda II", "Mother 3"] {
            assert_eq!(console_in_name(plain), None, "{plain}");
        }
    }

    #[test]
    fn rom_file_types_name_real_consoles() {
        for ext in ["nes", "fds", "sfc", "gb", "gbc", "gba", "nds", "3ds", "n64", "nsp", "wbfs", "vpk", "gdi", "md", "32x", "sms", "gg", "pce", "ngp", "ngc", "ws", "wsc", "lnx", "vb", "a26", "a52", "a78", "col", "vec", "min", "d64", "adf"] {
            let slug = for_extension(ext).unwrap();
            assert_eq!(canonical(slug), Some(slug), "{ext}");
        }
        assert_eq!(for_extension("GBA"), Some("gba"));
        assert_eq!(for_extension("iso"), None);
        assert_eq!(for_extension("zip"), None);
    }

    #[test]
    fn folder_names_become_romm_slugs() {
        assert_eq!(canonical("snes"), Some("snes"));
        assert_eq!(canonical("SNES"), Some("snes"));
        assert_eq!(canonical("megadrive"), Some("genesis"));
        assert_eq!(canonical("genesis-slash-megadrive"), Some("genesis"));
        assert_eq!(canonical("ps"), Some("psx"));
        assert_eq!(canonical("psx"), Some("psx"));
        assert_eq!(canonical("gc"), Some("ngc"));
        assert_eq!(canonical("Nintendo 64"), Some("n64"));
        assert_eq!(canonical("Super Nintendo"), Some("snes"));
        assert_eq!(canonical("game_boy_advance"), Some("gba"));
        assert_eq!(canonical("pce"), Some("tg16"));
        assert_eq!(canonical("my-random-stuff"), None);
        assert_eq!(slug_for_folder("My Stuff"), "my stuff");
    }

    #[test]
    fn catalog_names_match_romm_slugs() {
        // Our catalog says "psx" and "genesis"; older RomM servers say "ps" and
        // "genesis-slash-megadrive".
        assert!(same("psx", "ps"));
        assert!(same("genesis", "genesis-slash-megadrive"));
        assert!(same("pce", "tg16"));
        assert!(same("ws", "wonderswan"));
        assert!(!same("gb", "gbc"));
    }

    #[test]
    fn display_names() {
        assert_eq!(display_name("snes"), "Super Nintendo Entertainment System");
        assert_eq!(display_name("whatever"), "whatever");
    }
}
