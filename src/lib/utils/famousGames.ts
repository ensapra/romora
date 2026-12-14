// A few of the best-known games per console (by Romora's console slug), for the Store banner when
// the player has none for an emulator's console. Names are No-Intro / Redump dump names, which
// covers Addons look pictures up by; the pictures are fetched when first shown and kept in the cache folder.

const famous: Record<string, string[]> = {
  "nes": ["Super Mario Bros. 3 (USA)", "Legend of Zelda, The (USA)", "Metroid (USA)"],
  "snes": ["Super Mario World (USA)", "Legend of Zelda, The - A Link to the Past (USA)", "Chrono Trigger (USA)"],
  "n64": ["Super Mario 64 (USA)", "Legend of Zelda, The - Ocarina of Time (USA)", "Mario Kart 64 (USA)"],
  "gb": ["Super Mario Land (World)", "Legend of Zelda, The - Link's Awakening (USA, Europe)"],
  "gbc": ["Legend of Zelda, The - Oracle of Seasons (Europe) (En,Fr,De,Es,It)", "Super Mario Bros. Deluxe (USA, Europe)"],
  "gba": ["Legend of Zelda, The - The Minish Cap (USA)", "Metroid Fusion (USA)", "Mario Kart - Super Circuit (USA)"],
  "nds": ["New Super Mario Bros. (USA)", "Mario Kart DS (USA) (En,Fr,De,Es,It)", "Legend of Zelda, The - Phantom Hourglass (Europe) (En,Fr,De,Es,It)"],
  "3ds": ["Legend of Zelda, The - A Link Between Worlds (Europe) (En,Fr,De,Es,It)", "Mario Kart 7 (USA)"],
  "ngc": ["Metroid Prime (USA)", "Super Smash Bros. Melee (USA)", "Pikmin (USA)"],
  "wii": ["Super Mario Galaxy (USA)", "Mario Kart Wii (USA)", "Legend of Zelda, The - Twilight Princess (USA)"],
  "psx": ["Crash Bandicoot (USA)", "Spyro the Dragon (USA)", "Castlevania - Symphony of the Night (USA)"],
  "ps2": ["Shadow of the Colossus (USA)", "Ico (USA)", "Kingdom Hearts (USA)"],
  "psp": ["God of War - Chains of Olympus (USA)", "Patapon (USA)"],
  "genesis": ["Sonic The Hedgehog 2 (USA)", "Streets of Rage 2 (USA)", "Gunstar Heroes (USA)"],
  "sms": ["Alex Kidd in Miracle World (USA, Europe)", "Phantasy Star (USA, Europe)"],
  "dc": ["Sonic Adventure (USA)", "Jet Grind Radio (USA)", "Crazy Taxi (USA)"],
  "saturn": ["NiGHTS into Dreams... (Europe)", "Panzer Dragoon Saga (USA) (Disc 1)", "Sega Rally Championship (USA)"],
  "tg16": ["Bonk's Adventure (USA)", "R-Type (USA)", "Ninja Spirit (USA)"],
};

/** Dump names of a console's best-known games, best first (empty when we know none). */
export function famousGames(platform: string): string[] {
  return famous[platform] ?? [];
}
