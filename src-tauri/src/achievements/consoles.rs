//! Which RetroAchievements console a game's platform is, and how RetroAchievements hashes
//! its ROMs. Console ids are rcheevos' `RC_CONSOLE_*` values.

/// How a console's ROMs are identified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hashing {
    /// MD5 of the whole file.
    Whole,
    /// MD5 after dropping a copier header: iNES/FDS (16 bytes), SNES and PC Engine (512),
    /// Lynx (64), Atari 7800 (128).
    Nes,
    Snes,
    Pce,
    Lynx,
    Atari7800,
    /// MD5 of the big-endian (`.z64`) byte order.
    N64,
    /// Disc images and systems that hash parts of the game; matched by title instead.
    ByTitle,
}

struct Console {
    id: u32,
    hashing: Hashing,
    /// RomM platform slugs (and common folder names) for it.
    slugs: &'static [&'static str],
}

use Hashing::*;

const CONSOLES: &[Console] = &[
    Console { id: 1, hashing: Whole, slugs: &["genesis", "megadrive", "genesis-slash-megadrive", "md"] },
    Console { id: 2, hashing: N64, slugs: &["n64"] },
    Console { id: 3, hashing: Snes, slugs: &["snes", "sfam", "superfamicom"] },
    Console { id: 4, hashing: Whole, slugs: &["gb"] },
    Console { id: 5, hashing: Whole, slugs: &["gba"] },
    Console { id: 6, hashing: Whole, slugs: &["gbc"] },
    Console { id: 7, hashing: Nes, slugs: &["nes", "famicom"] },
    Console { id: 8, hashing: Pce, slugs: &["pce", "tg16", "turbografx16--1", "turbografx-16-slash-pc-engine"] },
    Console { id: 9, hashing: ByTitle, slugs: &["segacd", "sega-cd", "megacd"] },
    Console { id: 10, hashing: Whole, slugs: &["sega32", "32x", "sega-32x"] },
    Console { id: 11, hashing: Whole, slugs: &["sms", "mastersystem", "sega-master-system"] },
    Console { id: 12, hashing: ByTitle, slugs: &["psx", "ps", "ps1"] },
    Console { id: 13, hashing: Lynx, slugs: &["lynx", "atari-lynx"] },
    Console { id: 14, hashing: Whole, slugs: &["ngp", "ngpc", "neo-geo-pocket", "neo-geo-pocket-color"] },
    Console { id: 15, hashing: Whole, slugs: &["gamegear", "gg", "game-gear"] },
    Console { id: 16, hashing: ByTitle, slugs: &["ngc", "gc", "gamecube"] },
    Console { id: 17, hashing: Whole, slugs: &["jaguar", "atari-jaguar"] },
    Console { id: 18, hashing: ByTitle, slugs: &["nds"] },
    Console { id: 19, hashing: ByTitle, slugs: &["wii"] },
    Console { id: 21, hashing: ByTitle, slugs: &["ps2"] },
    Console { id: 23, hashing: Whole, slugs: &["odyssey-2", "odyssey2", "odyssey-2-slash-videopac-g7000"] },
    Console { id: 24, hashing: Whole, slugs: &["pokemon-mini", "pokemini"] },
    Console { id: 25, hashing: Whole, slugs: &["atari2600", "atari-2600"] },
    Console { id: 27, hashing: ByTitle, slugs: &["arcade", "mame", "fbneo"] },
    Console { id: 28, hashing: Whole, slugs: &["virtualboy", "virtual-boy", "vb"] },
    Console { id: 29, hashing: Whole, slugs: &["msx", "msx2"] },
    Console { id: 33, hashing: Whole, slugs: &["sg1000", "sg-1000"] },
    Console { id: 39, hashing: ByTitle, slugs: &["saturn", "sega-saturn"] },
    Console { id: 40, hashing: ByTitle, slugs: &["dc", "dreamcast"] },
    Console { id: 41, hashing: ByTitle, slugs: &["psp"] },
    Console { id: 43, hashing: ByTitle, slugs: &["3do"] },
    Console { id: 44, hashing: Whole, slugs: &["colecovision", "coleco"] },
    Console { id: 45, hashing: Whole, slugs: &["intellivision"] },
    Console { id: 46, hashing: Whole, slugs: &["vectrex"] },
    Console { id: 51, hashing: Atari7800, slugs: &["atari7800", "atari-7800"] },
    Console { id: 53, hashing: Whole, slugs: &["ws", "wsc", "wonderswan", "wonderswan-color"] },
    Console { id: 56, hashing: ByTitle, slugs: &["neogeocd", "neo-geo-cd"] },
    Console { id: 57, hashing: Whole, slugs: &["fairchild-channel-f", "channelf"] },
    Console { id: 62, hashing: ByTitle, slugs: &["3ds"] },
    Console { id: 76, hashing: ByTitle, slugs: &["pcecd", "pce-cd", "turbografx-cd"] },
    Console { id: 78, hashing: ByTitle, slugs: &["nintendo-dsi", "dsi"] },
    Console { id: 81, hashing: Nes, slugs: &["fds", "famicom-disk-system"] },
];

/// The RetroAchievements console for a platform slug, and how to hash its ROMs.
pub fn lookup(slug: &str) -> Option<(u32, Hashing)> {
    let slug = slug.to_ascii_lowercase();
    CONSOLES.iter().find(|c| c.slugs.contains(&slug.as_str())).map(|c| (c.id, c.hashing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_every_console_the_catalog_runs_that_has_achievements() {
        for slug in ["n64", "snes", "nes", "genesis", "sms", "gb", "gbc", "gba", "pce", "ngp", "ws", "nds", "psx", "ps2", "psp", "dc", "3ds"] {
            assert!(lookup(slug).is_some(), "{slug}");
        }
        assert_eq!(lookup("SNES"), Some((3, Hashing::Snes)));
        assert_eq!(lookup("ps4"), None);
        // Slugs are unique.
        let mut all: Vec<&str> = CONSOLES.iter().flat_map(|c| c.slugs.iter().copied()).collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }
}
