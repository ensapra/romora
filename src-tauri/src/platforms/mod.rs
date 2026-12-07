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
    // Console ids the Addons' sources use (Quiver, RecompLauncher).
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

/// The libretro-thumbnails folder for a console, when libretro has one.
pub fn libretro_system(name: &str) -> Option<&'static str> {
    let slug = canonical(name)?;
    romm_data::LIBRETRO.iter().find(|(s, _)| *s == slug).map(|(_, n)| *n)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn names_and_thumbnail_systems() {
        assert_eq!(display_name("snes"), "Super Nintendo Entertainment System");
        assert_eq!(display_name("whatever"), "whatever");
        assert_eq!(libretro_system("megadrive"), Some("Sega - Mega Drive - Genesis"));
        assert_eq!(libretro_system("whatever"), None);
    }
}
